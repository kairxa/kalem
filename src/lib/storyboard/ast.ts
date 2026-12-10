import {
  classifyScriptLine,
  endsWithHardBreak,
  isContinuationIndent,
  parseBlockHeader,
  parsePanelHeader,
  parseSpreadMetaLine,
  parseStandaloneImage,
} from './classify';
import {
  buildMask,
  detectNewline,
  hasGitConflictMarkers,
  splitLines,
  trimAsciiWs,
  trimEndAsciiWs,
  type MaskInfo,
  type Newline,
  type RawLine,
} from './mask';

export type BlockKind = 'page' | 'spread' | 'blank';
type RoughSide = 'leading' | 'trailing';
type ScriptLineKind = 'blank' | 'masked' | 'beat' | 'dialogue' | 'sfx' | 'caption';
type DiagnosticKind = 'unterminated_comment' | 'critic_crosses_block';

export interface SpreadMeta {
  lead_label?: string | null;
  trail_label?: string | null;
  rough_side?: RoughSide | null;
}

export interface RoughRef {
  alt: string;
  path: string;
  from: number;
  to: number;
}

export interface ScriptLine {
  kind: ScriptLineKind;
  raw: string;
  eol: string;
  from: number;
  to: number;
  cues: string[];
  speaker?: string;
  modifier?: string;
  delimiter?: string;
  text: string;
  continuation_raws: [string, string][];
}

interface PanelBlock {
  index: number;
  raw_header: string;
  header_eol: string;
  label: string | null;
  from: number;
  to: number;
  lines: ScriptLine[];
  has_reveal: boolean;
}

export interface PageBlock {
  index: number;
  kind: BlockKind;
  raw_header: string;
  header_eol: string;
  label: string | null;
  from: number;
  to: number;
  spread_meta?: SpreadMeta;
  spread_meta_raw?: [string, string];
  rough?: RoughRef;
  rough_underlay?: RoughRef;
  prior_rough_leading?: RoughRef;
  prior_rough_trailing?: RoughRef;
  leading_lines: [string, string][];
  panels: PanelBlock[];
  has_reveal: boolean;
  critic_crosses_boundary: boolean;
}

interface Diagnostic {
  kind: DiagnosticKind;
  from: number;
  to: number;
}

export interface StoryboardDoc {
  has_bom: boolean;
  newline: Newline;
  preamble: string;
  blocks: PageBlock[];
  diagnostics: Diagnostic[];
  has_conflict_markers: boolean;
}

export function serializeSpreadMeta(meta: SpreadMeta): string {
  const clean: SpreadMeta = {};
  if (typeof meta.lead_label === 'string') clean.lead_label = meta.lead_label.replace(/[\r\n]/g, '');
  if (typeof meta.trail_label === 'string') clean.trail_label = meta.trail_label.replace(/[\r\n]/g, '');
  if (meta.rough_side === 'leading' || meta.rough_side === 'trailing') clean.rough_side = meta.rough_side;
  const json = JSON.stringify(clean)
    .replaceAll('<', '\\u003c')
    .replaceAll('>', '\\u003e')
    .replaceAll('-', '\\u002d');
  return `<!-- spread-meta: ${json} -->`;
}

function isLineMasked(line: RawLine, base: number, mask: MaskInfo): boolean {
  const rel = line.from - base;
  return rel < mask.masked.length && mask.masked[rel] === 1;
}

function tryAppendContinuation(
  scriptLines: ScriptLine[],
  line: RawLine,
  isMasked: boolean,
  mask: MaskInfo,
  codexNames: readonly string[],
): boolean {
  const prev = scriptLines[scriptLines.length - 1];
  if (!prev) return false;
  if (prev.kind !== 'blank' && prev.kind !== 'masked') {
    const continuesOpenSpan = mask.protectedSpans.some(
      ([sf, st]) => sf >= prev.from && sf < prev.to && st > prev.to && line.from < st,
    );
    if (continuesOpenSpan) {
      prev.text += '\n' + trimAsciiWs(line.text);
      prev.to = line.to;
      prev.continuation_raws.push([line.text, line.eol]);
      return true;
    }
  }
  if (isMasked || (prev.kind !== 'dialogue' && prev.kind !== 'caption' && prev.kind !== 'sfx')) {
    return false;
  }
  const prevRawTail =
    prev.continuation_raws.length > 0
      ? prev.continuation_raws[prev.continuation_raws.length - 1][0]
      : prev.raw;
  const prevHard = endsWithHardBreak(prevRawTail);
  const curTrimmed = trimAsciiWs(line.text);
  if (curTrimmed.length === 0 || (!prevHard && !isContinuationIndent(line.text))) return false;
  const candidate = classifyScriptLine(line, codexNames);
  if (candidate.kind === 'dialogue' || candidate.kind === 'caption' || candidate.kind === 'sfx') {
    return false;
  }
  if (prevHard) {
    const stripped = trimEndAsciiWs(prev.text);
    if (stripped.endsWith('\\')) prev.text = stripped.slice(0, -1);
  }
  prev.text += '\n' + curTrimmed;
  prev.to = line.to;
  prev.continuation_raws.push([line.text, line.eol]);
  return true;
}

function parsePanel(
  pIdx: number,
  label: string | null,
  pLines: RawLine[],
  base: number,
  mask: MaskInfo,
  codexNames: readonly string[],
): PanelBlock {
  const pHeader = pLines[0];
  const scriptLines: ScriptLine[] = [];
  let panelHasReveal = false;

  for (let k = 1; k < pLines.length; k++) {
    const line = pLines[k];
    const isMasked = isLineMasked(line, base, mask);
    if (tryAppendContinuation(scriptLines, line, isMasked, mask, codexNames)) continue;
    const parsed: ScriptLine = isMasked
      ? {
          kind: 'masked',
          raw: line.text,
          eol: line.eol,
          from: line.from,
          to: line.to,
          cues: [],
          text: trimAsciiWs(line.text),
          continuation_raws: [],
        }
      : classifyScriptLine(line, codexNames);
    if (parsed.cues.includes('reveal')) panelHasReveal = true;
    scriptLines.push(parsed);
  }

  return {
    index: pIdx,
    raw_header: pHeader.text,
    header_eol: pHeader.eol,
    label,
    from: pHeader.from,
    to: pLines[pLines.length - 1]?.to ?? pHeader.to,
    lines: scriptLines,
    has_reveal: panelHasReveal,
  };
}

function scanLeadingLines(
  lines: RawLine[],
  base: number,
  mask: MaskInfo,
): {
  rough?: RoughRef;
  roughUnderlay?: RoughRef;
  priorRoughLeading?: RoughRef;
  priorRoughTrailing?: RoughRef;
  leadingLines: [string, string][];
} {
  let rough: RoughRef | undefined;
  let roughUnderlay: RoughRef | undefined;
  let priorRoughLeading: RoughRef | undefined;
  let priorRoughTrailing: RoughRef | undefined;
  const leadingLines: [string, string][] = [];

  for (const line of lines) {
    if (!isLineMasked(line, base, mask)) {
      const img = parseStandaloneImage(line.text, line.from, line.to);
      if (img?.alt === 'rough' && !rough) rough = img;
      else if (img?.alt === 'rough underlay' && !roughUnderlay) roughUnderlay = img;
      else if (img?.alt === 'prior rough (leading)' && !priorRoughLeading) priorRoughLeading = img;
      else if (img?.alt === 'prior rough (trailing)' && !priorRoughTrailing) priorRoughTrailing = img;
    }
    leadingLines.push([line.text, line.eol]);
  }
  return { rough, roughUnderlay, priorRoughLeading, priorRoughTrailing, leadingLines };
}

function parseLeadingSpreadMeta(
  kind: BlockKind,
  blockLines: RawLine[],
): { spreadMeta?: SpreadMeta; spreadMetaRaw?: [string, string]; cursor: number } {
  if (kind !== 'spread' || blockLines.length <= 1) return { cursor: 1 };
  const parsedMeta = parseSpreadMetaLine(blockLines[1].text);
  if (!parsedMeta) return { cursor: 1 };
  return {
    spreadMeta: parsedMeta,
    spreadMetaRaw: [blockLines[1].text, blockLines[1].eol],
    cursor: 2,
  };
}

function collectPanelStarts(
  blockLines: RawLine[],
  cursor: number,
  base: number,
  mask: MaskInfo,
): [number, string | null][] {
  const panelStarts: [number, string | null][] = [];
  for (let offset = cursor; offset < blockLines.length; offset++) {
    const line = blockLines[offset];
    if (isLineMasked(line, base, mask)) continue;
    const hdr = parsePanelHeader(line.text);
    if (hdr) panelStarts.push([offset, hdr.label]);
  }
  return panelStarts;
}

function parseBlock(
  blockIdx: number,
  kind: BlockKind,
  label: string | null,
  blockLines: RawLine[],
  base: number,
  mask: MaskInfo,
  crossingSpans: [number, number][],
  codexNames: readonly string[],
): PageBlock {
  const header = blockLines[0];
  const blockFrom = header.from;
  const blockTo = blockLines[blockLines.length - 1]?.to ?? header.to;
  const { spreadMeta, spreadMetaRaw, cursor } = parseLeadingSpreadMeta(kind, blockLines);
  const panelStarts = collectPanelStarts(blockLines, cursor, base, mask);
  const leadingEnd = panelStarts.length > 0 ? panelStarts[0][0] : blockLines.length;
  const leading = scanLeadingLines(blockLines.slice(cursor, leadingEnd), base, mask);

  const panels: PanelBlock[] = [];
  let blockHasReveal = false;
  for (let pIdx = 0; pIdx < panelStarts.length; pIdx++) {
    const [pStart, pLabel] = panelStarts[pIdx];
    const pEnd = pIdx + 1 < panelStarts.length ? panelStarts[pIdx + 1][0] : blockLines.length;
    const panel = parsePanel(pIdx, pLabel, blockLines.slice(pStart, pEnd), base, mask, codexNames);
    if (panel.has_reveal) blockHasReveal = true;
    panels.push(panel);
  }

  return {
    index: blockIdx,
    kind,
    raw_header: header.text,
    header_eol: header.eol,
    label,
    from: blockFrom,
    to: blockTo,
    ...(spreadMeta ? { spread_meta: spreadMeta } : {}),
    ...(spreadMetaRaw ? { spread_meta_raw: spreadMetaRaw } : {}),
    ...(leading.rough ? { rough: leading.rough } : {}),
    ...(leading.roughUnderlay ? { rough_underlay: leading.roughUnderlay } : {}),
    ...(leading.priorRoughLeading ? { prior_rough_leading: leading.priorRoughLeading } : {}),
    ...(leading.priorRoughTrailing ? { prior_rough_trailing: leading.priorRoughTrailing } : {}),
    leading_lines: leading.leadingLines,
    panels,
    has_reveal: blockHasReveal,
    critic_crosses_boundary: crossingSpans.some(([sf, st]) => sf < blockTo && st > blockFrom),
  };
}

export function parseStoryboard(body: string, codexNames: readonly string[] = []): StoryboardDoc {
  const hasBom = body.startsWith('\uFEFF');
  const src = hasBom ? body.slice(1) : body;
  const base = hasBom ? 1 : 0;
  const newline = detectNewline(src);
  const lines = splitLines(src, base);
  const mask = buildMask(src, lines, base);

  const diagnostics: Diagnostic[] = [];
  if (mask.unterminatedComment !== null) {
    diagnostics.push({ kind: 'unterminated_comment', from: mask.unterminatedComment, to: body.length });
  }
  const crossingSpans: [number, number][] = [];
  for (const [spanFrom, spanTo, isCritic] of mask.protectedSpans) {
    const inner = src.slice(spanFrom - base, spanTo - base);
    if (!inner.split(/\r?\n/).some((l) => parseBlockHeader(l) !== null)) continue;
    crossingSpans.push([spanFrom, spanTo]);
    if (isCritic) diagnostics.push({ kind: 'critic_crosses_block', from: spanFrom, to: spanTo });
  }

  const headerIndices: [number, BlockKind, string | null][] = [];
  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx];
    if (isLineMasked(line, base, mask)) continue;
    const hdr = parseBlockHeader(line.text);
    if (hdr) headerIndices.push([idx, hdr[0], hdr[1]]);
  }

  const preamble = headerIndices.length > 0 ? src.slice(0, lines[headerIndices[0][0]].from - base) : src;
  const blocks = headerIndices.map(([lineIdx, kind, label], blockIdx) => {
    const endIdx = blockIdx + 1 < headerIndices.length ? headerIndices[blockIdx + 1][0] : lines.length;
    return parseBlock(
      blockIdx,
      kind,
      label,
      lines.slice(lineIdx, endIdx),
      base,
      mask,
      crossingSpans,
      codexNames,
    );
  });

  return {
    has_bom: hasBom,
    newline,
    preamble,
    blocks,
    diagnostics,
    has_conflict_markers: hasGitConflictMarkers(lines, mask.masked, base),
  };
}

export function serializeStoryboard(doc: StoryboardDoc): string {
  const nl = doc.newline === 'cr_lf' ? '\r\n' : '\n';
  let out = (doc.has_bom ? '\uFEFF' : '') + doc.preamble;
  for (const block of doc.blocks) {
    out += block.raw_header + block.header_eol;
    if (block.spread_meta_raw) out += block.spread_meta_raw[0] + block.spread_meta_raw[1];
    else if (block.spread_meta) out += serializeSpreadMeta(block.spread_meta) + nl;
    for (const [raw, eol] of block.leading_lines) out += raw + eol;
    for (const panel of block.panels) {
      out += panel.raw_header + panel.header_eol;
      for (const line of panel.lines) {
        out += line.raw + line.eol;
        for (const [cRaw, cEol] of line.continuation_raws) out += cRaw + cEol;
      }
    }
  }
  return out;
}
