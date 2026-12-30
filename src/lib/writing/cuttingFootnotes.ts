import { scanDialect } from '../editor/dialect/scan';

export interface Range {
  from: number;
  to: number;
}

export interface TextEdit {
  from: number;
  to: number;
  insert: string;
}

interface FootnoteDef {
  rawLabel: string;
  normLabel: string;
  start: number;
  end: number;
  labelStart: number;
  labelEnd: number;
  refsInDef: string[];
}

interface FootnoteRef {
  rawLabel: string;
  normLabel: string;
  start: number;
  end: number;
  labelStart: number;
  labelEnd: number;
  inDef: string | null;
}

export interface FootnoteParseResult {
  defs: FootnoteDef[];
  refs: FootnoteRef[];
  unresolvedRefs: FootnoteRef[];
  definedNorms: Set<string>;
}

const CASE_FOLD_MAP: Record<string, string> = {
  ß: 'ss', ẞ: 'ss', İ: 'i\u0307', ς: 'σ', Σ: 'σ', µ: 'μ', ſ: 's', ι: 'ι',
  K: 'k', Å: 'å', ﬀ: 'ff', ﬁ: 'fi', ﬂ: 'fl', ﬃ: 'ffi', ﬄ: 'ffl', ﬅ: 'st',
  ﬆ: 'st', ŉ: '\u02bcn', ǰ: 'j\u030c', ẖ: 'h\u0331', ẗ: 't\u0308', ẘ: 'w\u030a',
  ẙ: 'y\u030a', ẚ: 'a\u02be',
};

function foldUnicodeCase(input: string): string {
  let out = '';
  for (const ch of input) {
    out += CASE_FOLD_MAP[ch] ?? ch.toLowerCase();
  }
  return out;
}

const UNICODE_WS = /[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]+/g;
const TRIM_UNICODE_WS = /^[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]+|[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]+$/g;

export function normalizeFootnoteLabel(raw: string): string {
  return foldUnicodeCase(raw.replace(TRIM_UNICODE_WS, '').replace(UNICODE_WS, ' '));
}

export function mergeRanges(ranges: Range[]): Range[] {
  if (ranges.length <= 1) return ranges.map((r) => ({ from: r.from, to: r.to }));
  const sorted = ranges
    .map((r) => ({ from: r.from, to: r.to }))
    .sort((a, b) => a.from - b.from || a.to - b.to);
  const out: Range[] = [sorted[0]];
  for (let i = 1; i < sorted.length; i++) {
    const cur = sorted[i];
    const prev = out[out.length - 1];
    if (cur.from <= prev.to) {
      prev.to = Math.max(prev.to, cur.to);
    } else {
      out.push(cur);
    }
  }
  return out;
}

function maskRanges(text: string, ranges: Range[]): string {
  if (!ranges.length) return text;
  const chars = text.split('');
  for (const r of ranges) {
    const a = Math.max(0, r.from);
    const b = Math.min(chars.length, r.to);
    for (let i = a; i < b; i++) {
      if (chars[i] !== '\n' && chars[i] !== '\r') chars[i] = ' ';
    }
  }
  return chars.join('');
}

function criticSpans(text: string): { kind: string; from: number; to: number }[] {
  const { critic } = scanDialect(text);
  return critic.map((c) => ({ kind: c.kind, from: c.from, to: c.to }));
}

function findFencedLines(text: string): { ranges: Range[]; lineSet: Set<number> } {
  const lines = text.split('\n');
  const ranges: Range[] = [];
  const lineSet = new Set<number>();
  let offset = 0;
  let inFence: { ch: string; len: number } | null = null;
  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx];
    const lineEnd = offset + line.length;
    const trimmed = line.replace(/^ {0,3}/, '');
    const fence = /^(`{3,}|~{3,})/.exec(trimmed);
    if (inFence) {
      ranges.push({ from: offset, to: lineEnd });
      lineSet.add(idx);
      if (
        fence &&
        fence[1][0] === inFence.ch &&
        fence[1].length >= inFence.len &&
        trimmed.slice(fence[1].length).trim() === ''
      ) {
        inFence = null;
      }
    } else if (fence && !/^(?: {4}|\t)/.test(line)) {
      inFence = { ch: fence[1][0], len: fence[1].length };
      ranges.push({ from: offset, to: lineEnd });
      lineSet.add(idx);
    }
    offset = lineEnd + 1;
  }
  return { ranges, lineSet };
}

function maskExcluded(text: string): { masked: string; fencedLines: Set<number> } {
  const toMask: Range[] = [];
  for (const sp of criticSpans(text)) {
    if (sp.kind === 'comment' || sp.kind === 'delete') {
      toMask.push({ from: sp.from, to: sp.to });
    }
  }
  const { ranges: fenceRanges, lineSet: fencedLines } = findFencedLines(text);
  toMask.push(...fenceRanges);
  let masked = maskRanges(text, toMask);
  const inlineCode: Range[] = [];
  let i = 0;
  while (i < masked.length) {
    if (masked[i] === '`') {
      let ticks = 0;
      while (i + ticks < masked.length && masked[i + ticks] === '`') ticks++;
      const close = masked.indexOf('`'.repeat(ticks), i + ticks);
      if (close !== -1) {
        inlineCode.push({ from: i, to: close + ticks });
        i = close + ticks;
        continue;
      }
      i += ticks;
    } else {
      i++;
    }
  }
  masked = maskRanges(masked, inlineCode);
  return { masked, fencedLines };
}

function isDefContinuationLine(origLine: string, idx: number, fencedLines: Set<number>): boolean {
  if (fencedLines.has(idx)) return false;
  return /^(?: {4}|\t)/.test(origLine);
}

function scanDefContinuation(
  origLines: string[],
  fencedLines: Set<number>,
  startIdx: number,
  startPos: number,
): { end: number; nextIdx: number; nextPos: number } {
  let end = startPos;
  let nextIdx = startIdx;
  let nextPos = startPos;
  while (nextIdx < origLines.length) {
    const cont = origLines[nextIdx];
    const contEnd = nextPos + cont.length + (nextIdx + 1 < origLines.length ? 1 : 0);
    if (isDefContinuationLine(cont, nextIdx, fencedLines)) {
      end = contEnd;
      nextPos = contEnd;
      nextIdx++;
      continue;
    }
    if (cont.trim() !== '') break;
    let look = nextIdx + 1;
    let lookPos = contEnd;
    while (look < origLines.length && origLines[look].trim() === '') {
      lookPos += origLines[look].length + (look + 1 < origLines.length ? 1 : 0);
      look++;
    }
    if (look >= origLines.length || !isDefContinuationLine(origLines[look], look, fencedLines)) break;
    end = lookPos;
    nextPos = contEnd;
    nextIdx++;
  }
  return { end, nextIdx, nextPos };
}

function collectFootnoteDefs(
  origText: string,
  masked: string,
  fencedLines: Set<number>,
): { defs: FootnoteDef[]; definedNorms: Set<string> } {
  const defs: FootnoteDef[] = [];
  const definedNorms = new Set<string>();
  const origLines = origText.split('\n');
  const maskedLines = masked.split('\n');
  let pos = 0;
  let idx = 0;
  while (idx < maskedLines.length) {
    const line = maskedLines[idx];
    const lineEnd = pos + line.length + (idx + 1 < maskedLines.length ? 1 : 0);
    if (fencedLines.has(idx)) {
      pos = lineEnd;
      idx++;
      continue;
    }
    const m = /^ {0,3}\[\^([^\][\r\n]+)\]:/.exec(line);
    if (!m) {
      pos = lineEnd;
      idx++;
      continue;
    }
    const rawLabel = m[1];
    const normLabel = normalizeFootnoteLabel(rawLabel);
    if (!normLabel) {
      pos = lineEnd;
      idx++;
      continue;
    }
    if (definedNorms.has(normLabel)) throw new Error('ambiguous_duplicate_footnotes');
    definedNorms.add(normLabel);
    const labelStart = pos + line.indexOf('[^') + 2;
    const cont = scanDefContinuation(origLines, fencedLines, idx + 1, lineEnd);
    defs.push({
      rawLabel,
      normLabel,
      start: pos,
      end: cont.end,
      labelStart,
      labelEnd: labelStart + rawLabel.length,
      refsInDef: [],
    });
    pos = cont.nextPos;
    idx = cont.nextIdx;
  }
  return { defs, definedNorms };
}

function isEscaped(text: string, pos: number): boolean {
  let count = 0;
  let i = pos;
  while (i > 0 && text[i - 1] === '\\') {
    count++;
    i--;
  }
  return count % 2 === 1;
}

export function parseFootnotes(text: string): FootnoteParseResult {
  const { masked, fencedLines } = maskExcluded(text);
  const { defs, definedNorms } = collectFootnoteDefs(text, masked, fencedLines);
  const defAt = (offset: number): FootnoteDef | null =>
    defs.find((d) => offset >= d.start && offset < d.end) ?? null;

  const refs: FootnoteRef[] = [];
  const unresolvedRefs: FootnoteRef[] = [];
  const re = /\[\^([^\][\r\n]+)\]/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(masked)) !== null) {
    const start = match.index;
    const end = start + match[0].length;
    const rawLabel = match[1];
    if (isEscaped(masked, start) || !normalizeFootnoteLabel(rawLabel)) {
      continue;
    }
    const owningDef = defAt(start);
    if (owningDef && start === owningDef.labelStart - 2) continue;
    const normLabel = normalizeFootnoteLabel(rawLabel);
    const ref: FootnoteRef = {
      rawLabel,
      normLabel,
      start,
      end,
      labelStart: start + 2,
      labelEnd: start + 2 + rawLabel.length,
      inDef: owningDef ? owningDef.normLabel : null,
    };
    if (definedNorms.has(normLabel)) {
      refs.push(ref);
      if (owningDef && !owningDef.refsInDef.includes(normLabel)) owningDef.refsInDef.push(normLabel);
    } else {
      unresolvedRefs.push(ref);
    }
  }

  return { defs, refs, unresolvedRefs, definedNorms };
}

function transitiveClosure(defs: FootnoteDef[], roots: Iterable<string>): Set<string> {
  const byNorm = new Map(defs.map((d) => [d.normLabel, d]));
  const visited = new Set<string>();
  const stack = [...roots];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (visited.has(cur)) continue;
    visited.add(cur);
    const def = byNorm.get(cur);
    if (def) {
      for (const dep of def.refsInDef) {
        if (!visited.has(dep)) stack.push(dep);
      }
    }
  }
  return visited;
}

export function validateCuttingSelection(docText: string, from: number, to: number): string | null {
  if (from < 0 || to <= from || to > docText.length) return 'empty_selection';
  const spans = criticSpans(docText);
  for (let i = 0; i < spans.length; i++) {
    const sp = spans[i];
    const cutsStart = from > sp.from && from < sp.to;
    const cutsEnd = to > sp.from && to < sp.to;
    if (cutsStart || cutsEnd) return 'cutting_splits_critic_markup';
    if (
      i > 0 &&
      sp.kind === 'comment' &&
      spans[i - 1].kind === 'highlight' &&
      spans[i - 1].to === sp.from &&
      (from === sp.from || to === sp.from)
    ) {
      return 'cutting_splits_critic_markup';
    }
  }
  return null;
}

export interface ExtractedCutting {
  cuttingBody: string;
  orphanedDefRanges: Range[];
}

function expandOrphanDefRange(docText: string, def: FootnoteDef): Range {
  let start = def.start;
  let end = def.end;
  while (start > 0 && docText[start - 1] === '\n' && (start < 2 || docText[start - 2] === '\n')) {
    start--;
  }
  if (end < docText.length && docText[end] === '\n') end++;
  return { from: start, to: end };
}

export function extractCuttingWithFootnotes(
  docText: string,
  from: number,
  to: number,
): ExtractedCutting {
  const criticErr = validateCuttingSelection(docText, from, to);
  if (criticErr) throw new Error(criticErr);

  const selected = docText.slice(from, to);
  const parsed = parseFootnotes(docText);

  const selectedDirectRoots = new Set<string>();
  const outsideDirectRoots = new Set<string>();
  for (const r of parsed.refs) {
    if (r.inDef !== null) continue;
    (r.start >= from && r.end <= to ? selectedDirectRoots : outsideDirectRoots).add(r.normLabel);
  }

  const neededBySelection = transitiveClosure(parsed.defs, selectedDirectRoots);
  const neededOutside = transitiveClosure(parsed.defs, outsideDirectRoots);

  const appendedDefs: string[] = [];
  const rawOrphans: Range[] = [];
  for (const def of parsed.defs) {
    const defInsideSelection = def.start >= from && def.end <= to;
    if (!neededBySelection.has(def.normLabel) || defInsideSelection) continue;
    appendedDefs.push(docText.slice(def.start, def.end).trimEnd());
    if (!neededOutside.has(def.normLabel)) {
      rawOrphans.push(expandOrphanDefRange(docText, def));
    }
  }

  const cuttingBody =
    appendedDefs.length > 0
      ? `${selected.trimEnd()}\n\n${appendedDefs.join('\n\n')}`
      : selected;

  return { cuttingBody, orphanedDefRanges: mergeRanges(rawOrphans) };
}

function allocFreshLabel(rawBase: string, occupied: Set<string>): string {
  let n = 2;
  let candidateRaw = `${rawBase}-${n}`;
  let candidateNorm = normalizeFootnoteLabel(candidateRaw);
  while (occupied.has(candidateNorm)) {
    n++;
    candidateRaw = `${rawBase}-${n}`;
    candidateNorm = normalizeFootnoteLabel(candidateRaw);
  }
  occupied.add(candidateNorm);
  return candidateRaw;
}

function applyLabelRenames(text: string, parsed: FootnoteParseResult, renameMap: Map<string, string>): string {
  if (renameMap.size === 0) return text;
  const edits: TextEdit[] = [];
  for (const def of parsed.defs) {
    const next = renameMap.get(def.normLabel);
    if (next) edits.push({ from: def.labelStart, to: def.labelEnd, insert: next });
  }
  for (const ref of parsed.refs) {
    const next = renameMap.get(ref.normLabel);
    if (next) edits.push({ from: ref.labelStart, to: ref.labelEnd, insert: next });
  }
  edits.sort((a, b) => b.from - a.from);
  let out = text;
  for (const e of edits) {
    out = out.slice(0, e.from) + e.insert + out.slice(e.to);
  }
  return out;
}

export function disambiguateFootnotesForMerge(bodies: string[]): { bodies: string[]; renamedCount: number } {
  const analyses = bodies.map((b) => parseFootnotes(b));
  const allOccupied = new Set<string>();
  for (const a of analyses) {
    for (const d of a.defs) allOccupied.add(d.normLabel);
    for (const r of a.refs) allOccupied.add(r.normLabel);
    for (const r of a.unresolvedRefs) allOccupied.add(r.normLabel);
  }

  const outBodies: string[] = [];
  const priorDefs = new Set<string>();
  let renamedCount = 0;

  for (let idx = 0; idx < bodies.length; idx++) {
    const a = analyses[idx];
    const otherUnresolved = new Set<string>();
    for (let j = 0; j < analyses.length; j++) {
      if (j === idx) continue;
      for (const r of analyses[j].unresolvedRefs) otherUnresolved.add(r.normLabel);
    }
    const renameMap = new Map<string, string>();
    for (const def of a.defs) {
      if (priorDefs.has(def.normLabel) || otherUnresolved.has(def.normLabel)) {
        const fresh = allocFreshLabel(def.rawLabel, allOccupied);
        renameMap.set(def.normLabel, fresh);
        priorDefs.add(normalizeFootnoteLabel(fresh));
        renamedCount++;
      } else {
        priorDefs.add(def.normLabel);
      }
    }
    outBodies.push(applyLabelRenames(bodies[idx], a, renameMap));
  }

  return { bodies: outBodies, renamedCount };
}

export interface PreparedCuttingInsert {
  proseToInsert: string;
  defsToAppend: string;
  renamedCount: number;
  targetEdits: TextEdit[];
}

export function prepareCuttingInsert(
  targetDocText: string,
  cuttingBody: string,
): PreparedCuttingInsert {
  const targetParsed = parseFootnotes(targetDocText);
  const cutParsed = parseFootnotes(cuttingBody);

  const targetReserved = new Set<string>();
  for (const d of targetParsed.defs) targetReserved.add(d.normLabel);
  for (const r of targetParsed.refs) targetReserved.add(r.normLabel);
  for (const r of targetParsed.unresolvedRefs) targetReserved.add(r.normLabel);

  const cutUnresolved = new Set<string>(cutParsed.unresolvedRefs.map((r) => r.normLabel));
  const cutDefined = new Set<string>(cutParsed.defs.map((d) => d.normLabel));
  const allOccupied = new Set<string>([...targetReserved, ...cutUnresolved, ...cutDefined]);

  const targetRenameMap = new Map<string, string>();
  let renamedCount = 0;
  for (const def of targetParsed.defs) {
    if (cutUnresolved.has(def.normLabel)) {
      targetRenameMap.set(def.normLabel, allocFreshLabel(def.rawLabel, allOccupied));
      renamedCount++;
    }
  }
  const targetEdits: TextEdit[] = [];
  if (targetRenameMap.size > 0) {
    for (const def of targetParsed.defs) {
      const next = targetRenameMap.get(def.normLabel);
      if (next) targetEdits.push({ from: def.labelStart, to: def.labelEnd, insert: next });
    }
    for (const ref of targetParsed.refs) {
      const next = targetRenameMap.get(ref.normLabel);
      if (next) targetEdits.push({ from: ref.labelStart, to: ref.labelEnd, insert: next });
    }
  }

  const cutRenameMap = new Map<string, string>();
  for (const def of cutParsed.defs) {
    if (targetReserved.has(def.normLabel)) {
      cutRenameMap.set(def.normLabel, allocFreshLabel(def.rawLabel, allOccupied));
      renamedCount++;
    }
  }
  const rewritten = applyLabelRenames(cuttingBody, cutParsed, cutRenameMap);
  const finalParsed = parseFootnotes(rewritten);
  if (finalParsed.defs.length === 0) {
    return { proseToInsert: rewritten, defsToAppend: '', renamedCount, targetEdits };
  }

  const defChunks: string[] = [];
  const defRanges: Range[] = [];
  for (const d of finalParsed.defs) {
    defChunks.push(rewritten.slice(d.start, d.end).trimEnd());
    defRanges.push({ from: d.start, to: d.end });
  }
  defRanges.sort((a, b) => b.from - a.from);
  let prose = rewritten;
  for (const r of defRanges) {
    prose = prose.slice(0, r.from) + prose.slice(r.to);
  }
  prose = prose.replace(/\n{3,}/g, '\n\n').trimEnd();
  return {
    proseToInsert: prose,
    defsToAppend: defChunks.join('\n\n'),
    renamedCount,
    targetEdits,
  };
}
