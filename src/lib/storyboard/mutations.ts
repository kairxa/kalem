import { Text, Transaction, type EditorState, type TransactionSpec } from '@codemirror/state';
import { resolveAsset } from '../assets';
import type { RefreshReplacement } from '../ipc/types/RefreshReplacement';
import { parseBlockHeader, parsePanelHeader } from './classify';
import {
  parseStoryboard,
  serializeSpreadMeta,
  type BlockKind,
  type PageBlock,
  type StoryboardDoc,
} from './index';
import { buildMask, splitLines } from './mask';
import {
  blockHeadingLine,
  formatRoughDest,
  hasStructuralRegression,
  rebuildBlockRaw,
  resolveSplitRoughs,
  stripHeadingAndRoughLines,
} from './mutationsBlock';
import { isSketchPath } from './sketch';

const NON_BLOCK_HEADING_RE = /^ {0,3}##\s+/;
const FOOTNOTE_DEF_RE = /^ {0,3}\[\^[^\]\s]+\]:/;

export type MutationBlockReason = 'conflict' | 'unterminated' | 'critic';
type BodyTextIssue = 'block_header' | 'unclosed_block';
export type UpdateBlockOutcome = 'applied' | 'noop' | 'stale' | 'invalid' | 'blocked';

export function hasUnterminatedComment(parsed: StoryboardDoc): boolean {
  return parsed.diagnostics.some((d) => d.kind === 'unterminated_comment');
}

export function blockMutationBlocked(
  parsed: StoryboardDoc,
  targetIndices: readonly number[] = [],
): MutationBlockReason | null {
  if (parsed.has_conflict_markers) return 'conflict';
  if (hasUnterminatedComment(parsed)) return 'unterminated';
  for (const idx of targetIndices) {
    if (parsed.blocks[idx]?.critic_crosses_boundary) return 'critic';
  }
  return null;
}

function nlOf(doc: StoryboardDoc): string {
  return doc.newline === 'cr_lf' ? '\r\n' : '\n';
}

function containsUnmaskedBlockHeader(text: string): boolean {
  const lines = splitLines(text, 0);
  const mask = buildMask(text, lines, 0);
  for (const ln of lines) {
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    if (parseBlockHeader(ln.text) !== null) return true;
  }
  return false;
}

export function containsUnmaskedPanelHeader(text: string): boolean {
  const lines = splitLines(text, 0);
  const mask = buildMask(text, lines, 0);
  for (const ln of lines) {
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    if (parsePanelHeader(ln.text) !== null) return true;
  }
  return false;
}

function hasUnclosedConstruct(text: string): boolean {
  if (!text) return false;
  const sep = text.endsWith('\n') ? '' : '\n';
  const probe = `${text}${sep}## Page — __kalem_probe__\n`;
  const lines = splitLines(probe, 0);
  const mask = buildMask(probe, lines, 0);
  const sentinel = lines[lines.length - 1];
  return sentinel !== undefined && sentinel.from < mask.masked.length && mask.masked[sentinel.from] === 1;
}

export function bodyTextIssue(text: string): BodyTextIssue | null {
  const normalized = text.replace(/\r\n|\r/g, '\n');
  if (containsUnmaskedBlockHeader(normalized)) return 'block_header';
  if (hasUnclosedConstruct(normalized)) return 'unclosed_block';
  return null;
}

function replaceDocDiff(state: EditorState, nextText: string): TransactionSpec | null {
  const cur = state.doc.toString();
  const next = nextText.replace(/\r\n|\r/g, '\n');
  if (cur === next) return null;
  let start = 0;
  while (start < cur.length && start < next.length && cur[start] === next[start]) start++;
  let endA = cur.length;
  let endB = next.length;
  while (endA > start && endB > start && cur[endA - 1] === next[endB - 1]) {
    endA--;
    endB--;
  }
  return { changes: [{ from: start, to: endA, insert: Text.of(next.slice(start, endB).split('\n')) }] };
}

export function splitChapterEndTail(lastRaw: string): { editable: string; suffix: string } {
  const lines = splitLines(lastRaw, 0);
  const mask = buildMask(lastRaw, lines, 0);
  let lastPanelIdx = 0;
  for (let i = 1; i < lines.length; i++) {
    const ln = lines[i];
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    if (parsePanelHeader(ln.text) !== null) lastPanelIdx = i;
  }
  for (let i = lastPanelIdx + 1; i < lines.length; i++) {
    const ln = lines[i];
    if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) continue;
    if (NON_BLOCK_HEADING_RE.test(ln.text) || FOOTNOTE_DEF_RE.test(ln.text)) {
      return { editable: lastRaw.slice(0, ln.from), suffix: lastRaw.slice(ln.from) };
    }
  }
  return { editable: lastRaw, suffix: '' };
}

function splitFixedTail(src: string, blocks: PageBlock[]): { rawBlocks: string[]; tail: string } {
  const rawBlocks = blocks.map((b) => src.slice(b.from, b.to));
  if (!rawBlocks.length) return { rawBlocks, tail: '' };
  const last = rawBlocks[rawBlocks.length - 1];
  const { editable, suffix } = splitChapterEndTail(last);
  rawBlocks[rawBlocks.length - 1] = editable;
  return { rawBlocks, tail: suffix };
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
  if (blockMutationBlocked(parsed, targetIndex === null ? [] : [targetIndex])) return null;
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
  if (blockIndex < 0 || blockIndex >= parsed.blocks.length) return null;
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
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
  const len = parsed.blocks.length;
  if (fromIndex < 0 || fromIndex >= len || toIndex < 0 || toIndex >= len || fromIndex === toIndex) {
    return null;
  }
  if (blockMutationBlocked(parsed, [fromIndex, toIndex])) return null;
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const [moved] = rawBlocks.splice(fromIndex, 1);
  rawBlocks.splice(toIndex, 0, moved);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export interface MergeSpreadOpts {
  roughPath?: string | null;
  expectedLeadRough?: string | null;
  expectedTrailRough?: string | null;
}

function matchesExpectedMergeRoughs(a: PageBlock, b: PageBlock, opts?: MergeSpreadOpts): boolean {
  if (opts?.expectedLeadRough !== undefined && (a.rough?.path ?? null) !== opts.expectedLeadRough) {
    return false;
  }
  if (opts?.expectedTrailRough !== undefined && (b.rough?.path ?? null) !== opts.expectedTrailRough) {
    return false;
  }
  return true;
}

function buildSpreadMetaOverride(aLabel: string | null, bLabel: string | null): string[] {
  if (!aLabel && !bLabel) return [];
  return [
    serializeSpreadMeta({
      ...(aLabel ? { lead_label: aLabel } : {}),
      ...(bLabel ? { trail_label: bLabel } : {}),
    }),
  ];
}

export function buildMergeSpreadSpec(
  state: EditorState,
  firstIndex: number,
  opts?: MergeSpreadOpts,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (firstIndex < 0 || firstIndex + 1 >= parsed.blocks.length) return null;
  if (blockMutationBlocked(parsed, [firstIndex, firstIndex + 1])) return null;
  const a = parsed.blocks[firstIndex];
  const b = parsed.blocks[firstIndex + 1];
  if (a.kind !== 'page' || b.kind !== 'page') return null;
  if (!matchesExpectedMergeRoughs(a, b, opts)) return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const bodyA = stripHeadingAndRoughLines(rawBlocks[firstIndex]).restLines.join(nl).trim();
  const bodyB = stripHeadingAndRoughLines(rawBlocks[firstIndex + 1]).restLines.join(nl).trim();
  const mergedRaw = rebuildBlockRaw(rawBlocks[firstIndex], a, nl, {
    kind: 'spread',
    label: a.label ?? b.label,
    metaOverride: buildSpreadMetaOverride(a.label, b.label),
    roughPath: opts?.roughPath ?? null,
    underlayPath: null,
    priorLeading: a.rough?.path ?? null,
    priorTrailing: b.rough?.path ?? null,
    bodyOverride: [bodyA, bodyB].filter(Boolean).join(`${nl}${nl}`),
  });
  rawBlocks.splice(firstIndex, 2, mergedRaw);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export interface SplitSpreadOpts {
  p1Underlay?: string | null;
  p2Underlay?: string | null;
}

export function buildSplitSpreadSpec(
  state: EditorState,
  blockIndex: number,
  opts?: SplitSpreadOpts,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind !== 'spread') return null;
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  const raw = rawBlocks[blockIndex];
  const { restLines } = stripHeadingAndRoughLines(raw);
  const leadLabel = block.spread_meta?.lead_label ?? block.label ?? null;
  const trailLabel = block.spread_meta?.trail_label ?? null;
  const { p1Rough, p1PreservedSpreadRough, p2Rough } = resolveSplitRoughs(block);
  const p1Underlay = p1Rough ? (opts?.p1Underlay ?? null) : null;
  const p2Underlay = p2Rough ? (opts?.p2Underlay ?? null) : null;

  const p1Raw = rebuildBlockRaw(raw, block, nl, {
    kind: 'page',
    label: leadLabel,
    metaOverride: [],
    roughPath: p1Rough,
    underlayPath: p1Underlay,
    priorLeading: p1PreservedSpreadRough,
    priorTrailing: null,
    bodyOverride: restLines.join(nl).trim(),
  });
  const p2Lines: string[] = [blockHeadingLine('page', trailLabel)];
  if (p2Rough) {
    p2Lines.push(`![rough](${formatRoughDest(p2Rough)})`);
    if (p2Underlay) {
      p2Lines.push(`![rough underlay](${formatRoughDest(p2Underlay)})`);
    }
  }
  p2Lines.push('', '### Panel');
  const p2Raw = p2Lines.join(nl) + nl;
  rawBlocks.splice(blockIndex, 1, p1Raw, p2Raw);
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, tail));
}

export interface SetRoughOpts {
  expectedRough?: string | null;
  underlayPath?: string | null;
  addToHistory?: boolean;
}

export function buildSetRoughSpec(
  state: EditorState,
  blockIndex: number,
  relPath: string | null,
  opts?: SetRoughOpts,
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const block = parsed.blocks[blockIndex];
  if (!block || block.kind === 'blank') return null;
  if (blockMutationBlocked(parsed, [blockIndex])) return null;
  if (opts?.expectedRough !== undefined && (block.rough?.path ?? null) !== opts.expectedRough) {
    return null;
  }
  const nl = nlOf(parsed);
  const rawBlocks = parsed.blocks.map((b) => src.slice(b.from, b.to));
  const nextUnderlay =
    opts?.underlayPath !== undefined
      ? relPath && isSketchPath(relPath)
        ? opts.underlayPath
        : null
      : null;
  rawBlocks[blockIndex] = rebuildBlockRaw(rawBlocks[blockIndex], block, nl, {
    roughPath: relPath,
    underlayPath: nextUnderlay,
  });
  const spec = replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, ''));
  if (!spec) return null;
  return opts?.addToHistory === false
    ? { ...spec, annotations: Transaction.addToHistory.of(false) }
    : spec;
}

interface UpdateBlockPatch {
  label?: string | null;
  expectedLabel?: string | null;
  hasReveal?: boolean;
  bodyText?: string;
  expectedBodyText?: string;
  expectedPanelCount?: number;
  userEvent?: string;
  onOutcome?: (outcome: UpdateBlockOutcome, savedBody?: string, savedLabel?: string | null) => void;
}

function validateUpdatePreconditions(
  src: string,
  parsed: StoryboardDoc,
  blockIndex: number,
  patch: UpdateBlockPatch,
): { block: PageBlock; liveLf: string | undefined } | UpdateBlockOutcome {
  const block = parsed.blocks[blockIndex];
  if (!block) return 'stale';
  if (blockMutationBlocked(parsed, [blockIndex])) return 'blocked';
  if (patch.expectedLabel !== undefined && (block.label ?? null) !== patch.expectedLabel) {
    return 'stale';
  }
  const isLast = blockIndex === parsed.blocks.length - 1;
  const liveLf =
    patch.bodyText !== undefined || patch.expectedBodyText !== undefined
      ? extractBlockBodyText(src, block, '\n', isLast)
      : undefined;
  if (patch.expectedBodyText !== undefined && liveLf !== patch.expectedBodyText) {
    return 'stale';
  }
  if (patch.bodyText !== undefined && bodyTextIssue(patch.bodyText) !== null) return 'invalid';
  return { block, liveLf };
}

export function buildUpdateBlockSpec(
  state: EditorState,
  blockIndex: number,
  patch: UpdateBlockPatch,
): TransactionSpec | null {
  const report = (o: UpdateBlockOutcome, savedBody?: string, savedLabel?: string | null) => {
    patch.onOutcome?.(o, savedBody, savedLabel);
    return null;
  };
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  const check = validateUpdatePreconditions(src, parsed, blockIndex, patch);
  if (typeof check === 'string') return report(check);
  const { block, liveLf } = check;
  const nl = nlOf(parsed);
  const { rawBlocks, tail } = splitFixedTail(src, parsed.blocks);
  rawBlocks[blockIndex] = rebuildBlockRaw(rawBlocks[blockIndex], block, nl, {
    label: patch.label !== undefined ? (patch.label?.trim() || null) : undefined,
    hasReveal: patch.hasReveal,
    bodyOverride: patch.bodyText,
  });
  const nextText = rebuildDoc(parsed, rawBlocks, tail);
  const nextDoc = parseStoryboard(nextText);
  const nextBlock = nextDoc.blocks[blockIndex];
  if (
    hasStructuralRegression(parsed, nextDoc) ||
    (patch.expectedPanelCount !== undefined && nextBlock?.panels.length !== patch.expectedPanelCount)
  ) {
    return report('invalid');
  }
  const isLast = blockIndex === nextDoc.blocks.length - 1;
  const savedBody =
    patch.bodyText !== undefined
      ? extractBlockBodyText(nextText, nextBlock, '\n', isLast)
      : undefined;
  const savedLabel = nextBlock?.label ?? null;
  const spec = replaceDocDiff(state, nextText);
  if (!spec) return report('noop', liveLf, block.label ?? null);
  patch.onOutcome?.('applied', savedBody, savedLabel);
  return patch.userEvent
    ? { ...spec, annotations: Transaction.userEvent.of(patch.userEvent) }
    : spec;
}

export function extractBlockBodyText(src: string, block: PageBlock, nl: string, isLastBlock = false): string {
  const raw = src.slice(block.from, block.to);
  const slice = isLastBlock ? splitChapterEndTail(raw).editable : raw;
  return stripHeadingAndRoughLines(slice).restLines.join(nl).trimEnd();
}

export function refreshAlreadyApplied(
  body: string,
  docPath: string,
  replacements: readonly RefreshReplacement[],
): boolean {
  if (!replacements.length) return false;
  const parsed = parseStoryboard(body);
  if (blockMutationBlocked(parsed)) return false;
  for (const rep of replacements) {
    if (parsed.blocks.length !== rep.expected_block_count) return false;
    const block = parsed.blocks[rep.target_block_index];
    if (!block || block.kind === 'blank' || !block.rough) return false;
    if ((block.label ?? null) !== (rep.expected_label ?? null)) return false;
    const liveAsset = resolveAsset(docPath, block.rough.path);
    if (liveAsset !== rep.new_asset_path) return false;
    if (block.rough_underlay) return false;
    if (rep.old_asset_path && isSketchPath(rep.old_asset_path)) {
      const priorAsset = block.prior_rough_leading
        ? resolveAsset(docPath, block.prior_rough_leading.path)
        : null;
      if (priorAsset !== rep.old_asset_path) return false;
    }
  }
  return true;
}

function matchRefreshBlock(
  parsed: StoryboardDoc,
  docPath: string,
  rep: RefreshReplacement,
): PageBlock | null {
  if (parsed.blocks.length !== rep.expected_block_count) return null;
  const block = parsed.blocks[rep.target_block_index];
  if (!block || block.kind === 'blank' || block.critic_crosses_boundary) return null;
  if ((block.label ?? null) !== (rep.expected_label ?? null)) return null;
  const liveAsset = block.rough ? resolveAsset(docPath, block.rough.path) : null;
  if (liveAsset !== rep.old_asset_path) return null;
  return block;
}

export function buildRefreshTransaction(
  state: EditorState,
  docPath: string,
  replacements: readonly RefreshReplacement[],
): TransactionSpec | null {
  const src = state.sliceDoc();
  const parsed = parseStoryboard(src);
  if (!replacements.length || blockMutationBlocked(parsed)) return null;
  const nl = nlOf(parsed);
  const rawBlocks = parsed.blocks.map((b) => src.slice(b.from, b.to));
  let applied = 0;
  for (const rep of replacements) {
    const block = matchRefreshBlock(parsed, docPath, rep);
    if (!block) continue;
    const preserveSketch =
      block.rough && isSketchPath(block.rough.path) ? block.rough.path : undefined;
    rawBlocks[rep.target_block_index] = rebuildBlockRaw(rawBlocks[rep.target_block_index], block, nl, {
      roughPath: rep.rel_path,
      underlayPath: null,
      ...(preserveSketch !== undefined ? { priorLeading: preserveSketch } : {}),
    });
    applied++;
  }
  if (!applied) return null;
  return replaceDocDiff(state, rebuildDoc(parsed, rawBlocks, ''));
}
