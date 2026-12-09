import type { EditorState, TransactionSpec } from '@codemirror/state';
import { resolveAsset } from '../assets';
import type { RefreshReplacement } from '../ipc/types/RefreshReplacement';
import {
  parseStoryboard,
  serializeSpreadMeta,
  type BlockKind,
  type PageBlock,
  type StoryboardDoc,
} from './index';
import { buildMask, splitLines } from './mask';

const NON_BLOCK_HEADING_RE = /^##\s+/;
const FOOTNOTE_DEF_RE = /^\[\^[^\]\s]+\]:/;

function nlOf(doc: StoryboardDoc): string {
  return doc.newline === 'cr_lf' ? '\r\n' : '\n';
}

function replaceDocDiff(state: EditorState, nextText: string): TransactionSpec | null {
  const cur = state.doc.toString();
  const next = state.toText(nextText).toString();
  if (cur === next) return null;
  let start = 0;
  while (start < cur.length && start < next.length && cur[start] === next[start]) start++;
  let endA = cur.length;
  let endB = next.length;
  while (endA > start && endB > start && cur[endA - 1] === next[endB - 1]) {
    endA--;
    endB--;
  }
  return { changes: [{ from: start, to: endA, insert: next.slice(start, endB) }] };
}

function splitFixedTail(src: string, blocks: PageBlock[]): { rawBlocks: string[]; tail: string } {
  const rawBlocks = blocks.map((b) => src.slice(b.from, b.to));
  if (!rawBlocks.length) return { rawBlocks, tail: '' };
  const last = rawBlocks[rawBlocks.length - 1];
  const lines = splitLines(last, 0);
  const mask = buildMask(last, lines, 0);
  for (let i = 1; i < lines.length; i++) {
    const ln = lines[i];
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    const trimmed = ln.text.trim();
    if (NON_BLOCK_HEADING_RE.test(trimmed) || FOOTNOTE_DEF_RE.test(trimmed)) {
      rawBlocks[rawBlocks.length - 1] = last.slice(0, ln.from);
      return { rawBlocks, tail: last.slice(ln.from) };
    }
  }
  return { rawBlocks, tail: '' };
}

function appendSeparated(out: string, piece: string, nl: string): string {
  if (!piece) return out;
  if (!out) return piece;
  let sep = '';
  if (!out.endsWith(nl)) sep = nl + nl;
  else if (!out.endsWith(nl + nl)) sep = nl;
  return out + sep + piece;
}

function rebuildDoc(parsed: StoryboardDoc, rawBlocks: string[], tail: string): string {
  const nl = nlOf(parsed);
  const bom = parsed.has_bom ? '\uFEFF' : '';
  let body = '';
  for (const raw of rawBlocks) {
    body = appendSeparated(body, raw, nl);
  }
  if (tail) {
    body = appendSeparated(body, tail, nl);
  }
  const pre = parsed.preamble;
  if (!pre) return bom + body;
  if (!body) return bom + pre;
  const sep = pre.endsWith(nl) ? '' : nl;
  return bom + pre + sep + body;
}

function makeRawBlock(kind: BlockKind, nl: string): string {
  if (kind === 'blank') return `## Blank${nl}`;
  if (kind === 'spread') return `## Spread${nl}${nl}### Panel${nl}`;
  return `## Page${nl}${nl}### Panel${nl}`;
}

export function buildAddBlockSpec(
  state: EditorState,
  kind: BlockKind,
  targetIndex: number | null,
  before = false,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  const nl = nlOf(parsed);
  const raw = makeRawBlock(kind, nl);
  const insertAt = targetIndex === null
    ? parsed.blocks.length
    : before
      ? Math.max(0, Math.min(targetIndex, parsed.blocks.length))
      : Math.max(0, Math.min(targetIndex + 1, parsed.blocks.length));
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  rawBlocks.splice(insertAt, 0, raw);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function buildDeleteBlockSpec(state: EditorState, blockIndex: number): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  if (blockIndex < 0 || blockIndex >= parsed.blocks.length) return null;
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  rawBlocks.splice(blockIndex, 1);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function buildReorderBlockSpec(
  state: EditorState,
  fromIndex: number,
  toIndex: number,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  const len = parsed.blocks.length;
  if (fromIndex < 0 || fromIndex >= len || toIndex < 0 || toIndex >= len || fromIndex === toIndex) {
    return null;
  }
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const [moved] = rawBlocks.splice(fromIndex, 1);
  rawBlocks.splice(toIndex, 0, moved);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

function blockHeadingLine(kind: BlockKind, label: string | null): string {
  const kindWord = kind === 'spread' ? 'Spread' : kind === 'blank' ? 'Blank' : 'Page';
  const suffix = label?.trim() ? ` — ${label.trim()}` : '';
  return `## ${kindWord}${suffix}`;
}

function stripHeadingAndRoughLines(raw: string): { metaLines: string[]; restLines: string[]; trailingBlank: boolean } {
  const trimmedRaw = raw.replace(/(?:\r?\n)+$/, '');
  const trailingBlank = /(?:\r?\n){2,}$/.test(raw);
  const lines = trimmedRaw.split(/\r?\n/);
  const metaLines: string[] = [];
  const restLines: string[] = [];
  let inHeader = true;
  for (let i = 1; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();
    if (inHeader && /^<!--\s*spread-meta\b/.test(trimmed)) {
      metaLines.push(line);
      continue;
    }
    if (inHeader && /^!\[(rough|prior rough \((leading|trailing)\))\]\([^)]+\)\s*$/i.test(trimmed)) {
      continue;
    }
    if (inHeader && trimmed === '') {
      continue;
    }
    inHeader = false;
    restLines.push(line);
  }
  return { metaLines, restLines, trailingBlank };
}

interface RebuildOpts {
  kind?: BlockKind;
  label?: string | null;
  hasReveal?: boolean;
  roughPath?: string | null;
  priorLeading?: string | null;
  priorTrailing?: string | null;
  metaOverride?: string[] | null;
  bodyOverride?: string;
}

function appendRoughLines(out: string[], block: PageBlock, opts: RebuildOpts): void {
  const rough = opts.roughPath !== undefined ? opts.roughPath : (block.rough?.path ?? null);
  const lead = opts.priorLeading !== undefined ? opts.priorLeading : (block.prior_rough_leading?.path ?? null);
  const trail = opts.priorTrailing !== undefined ? opts.priorTrailing : (block.prior_rough_trailing?.path ?? null);
  if (rough) out.push(`![rough](${rough})`);
  if (lead) out.push(`![prior rough (leading)](${lead})`);
  if (trail) out.push(`![prior rough (trailing)](${trail})`);
}

function applyRevealCue(body: string, nl: string, hasReveal: boolean): string {
  const lines = body ? body.split(/\r?\n/) : [];
  if (!hasReveal) {
    return lines.map((l) => l.replace(/\[reveal\]\s*/gi, '')).join(nl);
  }
  if (lines.some((l) => /\[reveal\]/i.test(l))) return lines.join(nl);
  const panelIdx = lines.findIndex((l) => /^###\s+Panel\b/i.test(l.trim()));
  if (panelIdx >= 0) {
    const nextIdx = panelIdx + 1;
    if (nextIdx < lines.length && lines[nextIdx].trim()) {
      lines[nextIdx] = `[reveal] ${lines[nextIdx]}`;
    } else {
      lines.splice(nextIdx, 0, '[reveal]');
    }
    return lines.join(nl);
  }
  return ['### Panel', '[reveal]', ...lines].join(nl);
}

function rebuildBlockRaw(raw: string, block: PageBlock, nl: string, opts: RebuildOpts = {}): string {
  const { metaLines, restLines, trailingBlank } = stripHeadingAndRoughLines(raw);
  const kind = opts.kind ?? block.kind;
  const label = opts.label !== undefined ? opts.label : block.label;
  const effectiveMeta = opts.metaOverride !== undefined ? (opts.metaOverride ?? []) : metaLines;
  const out: string[] = [blockHeadingLine(kind, label), ...effectiveMeta];
  appendRoughLines(out, block, opts);
  let body = opts.bodyOverride !== undefined ? opts.bodyOverride : restLines.join(nl).trimEnd();
  if (opts.hasReveal !== undefined && opts.hasReveal !== block.has_reveal && kind !== 'blank') {
    body = applyRevealCue(body, nl, opts.hasReveal);
  }
  if (body.trim().length > 0) {
    out.push('', body);
  }
  return out.join(nl) + (trailingBlank ? nl + nl : nl);
}

export function buildMergeSpreadSpec(state: EditorState, firstIndex: number): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  if (firstIndex < 0 || firstIndex + 1 >= parsed.blocks.length) return null;
  const a = parsed.blocks[firstIndex];
  const b = parsed.blocks[firstIndex + 1];
  if (a.kind !== 'page' || b.kind !== 'page') return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const rawA = rawBlocks[firstIndex];
  const rawB = rawBlocks[firstIndex + 1];
  const bodyA = stripHeadingAndRoughLines(rawA).restLines.join(nl).trim();
  const bodyB = stripHeadingAndRoughLines(rawB).restLines.join(nl).trim();
  const mergedBody = [bodyA, bodyB].filter(Boolean).join(`${nl}${nl}`);
  const metaOverride = a.label || b.label
    ? [serializeSpreadMeta({
        ...(a.label ? { lead_label: a.label } : {}),
        ...(b.label ? { trail_label: b.label } : {}),
      })]
    : [];
  const mergedRaw = rebuildBlockRaw(rawA, a, nl, {
    kind: 'spread',
    label: a.label ?? b.label,
    metaOverride,
    roughPath: null,
    priorLeading: a.rough?.path ?? null,
    priorTrailing: b.rough?.path ?? null,
    bodyOverride: mergedBody,
  });
  rawBlocks.splice(firstIndex, 2, mergedRaw);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function buildSplitSpreadSpec(state: EditorState, blockIndex: number): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind !== 'spread') return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const raw = rawBlocks[blockIndex];
  const { restLines } = stripHeadingAndRoughLines(raw);
  const leadLabel = block.spread_meta?.lead_label ?? block.label ?? null;
  const trailLabel = block.spread_meta?.trail_label ?? null;
  const p1Raw = rebuildBlockRaw(raw, block, nl, {
    kind: 'page',
    label: leadLabel,
    metaOverride: [],
    roughPath: block.prior_rough_leading?.path ?? block.rough?.path ?? null,
    priorLeading: null,
    priorTrailing: null,
    bodyOverride: restLines.join(nl).trim(),
  });
  const p2Lines: string[] = [blockHeadingLine('page', trailLabel)];
  if (block.prior_rough_trailing?.path) {
    p2Lines.push(`![rough](${block.prior_rough_trailing.path})`);
  }
  p2Lines.push('', '### Panel');
  const p2Raw = p2Lines.join(nl) + nl;
  rawBlocks.splice(blockIndex, 1, p1Raw, p2Raw);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function buildSetRoughSpec(
  state: EditorState,
  blockIndex: number,
  relPath: string | null,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank') return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  rawBlocks[blockIndex] = rebuildBlockRaw(rawBlocks[blockIndex], block, nl, { roughPath: relPath });
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function buildUpdateBlockSpec(
  state: EditorState,
  blockIndex: number,
  patch: { label?: string | null; hasReveal?: boolean; bodyText?: string },
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers) return null;
  const block = parsed.blocks[blockIndex];
  if (!block) return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  rawBlocks[blockIndex] = rebuildBlockRaw(rawBlocks[blockIndex], block, nl, {
    label: patch.label !== undefined ? (patch.label?.trim() || null) : undefined,
    hasReveal: patch.hasReveal,
    bodyOverride: patch.bodyText,
  });
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export function extractBlockBodyText(src: string, block: PageBlock, nl: string): string {
  const slice = src.slice(block.from, block.to);
  const lines = splitLines(slice, 0);
  const mask = buildMask(slice, lines, 0);
  let cut = slice.length;
  for (let i = 1; i < lines.length; i++) {
    const ln = lines[i];
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    const trimmed = ln.text.trim();
    if (NON_BLOCK_HEADING_RE.test(trimmed) || FOOTNOTE_DEF_RE.test(trimmed)) {
      cut = ln.from;
      break;
    }
  }
  return stripHeadingAndRoughLines(slice.slice(0, cut)).restLines.join(nl).trimEnd();
}

export function refreshAlreadyApplied(
  body: string,
  docPath: string,
  replacements: readonly RefreshReplacement[],
): boolean {
  if (!replacements.length) return false;
  const parsed = parseStoryboard(body);
  if (parsed.has_conflict_markers) return false;
  for (const rep of replacements) {
    const block = parsed.blocks[rep.target_block_index];
    if (!block || block.kind === 'blank' || !block.rough) return false;
    const liveAsset = resolveAsset(docPath, block.rough.path);
    if (liveAsset !== rep.new_asset_path) return false;
  }
  return true;
}

export function buildRefreshTransaction(
  state: EditorState,
  docPath: string,
  replacements: readonly RefreshReplacement[],
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (parsed.has_conflict_markers || !replacements.length) return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  let applied = 0;
  for (const rep of replacements) {
    const block = parsed.blocks[rep.target_block_index];
    if (!block || block.kind === 'blank') continue;
    const liveAsset = block.rough ? resolveAsset(docPath, block.rough.path) : null;
    if (rep.old_asset_path !== null && liveAsset !== rep.old_asset_path) continue;
    if (rep.old_asset_path === null && liveAsset !== null) continue;
    rawBlocks[rep.target_block_index] = rebuildBlockRaw(rawBlocks[rep.target_block_index], block, nl, {
      roughPath: rep.rel_path,
    });
    applied++;
  }
  if (!applied) return null;
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}
