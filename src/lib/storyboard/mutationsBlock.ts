import { parsePanelHeader, parseStandaloneImage } from './classify';
import type { BlockKind, PageBlock, StoryboardDoc } from './index';
import { buildMask, splitLines } from './mask';
import { isSketchPath } from './sketch';

const FOOTNOTE_DEF_RE = /^ {0,3}\[\^[^\]\s]+\]:/;
const BLOCK_STRUCT_LINE_RE =
  /^ {0,3}(?:#{1,6}(?:[ \t]|$)|(?:`{3,}|~{3,})|>|(?:[-*_][ \t]*){3,}$|[-*+][ \t]|\d+[.)][ \t]|\||<[A-Za-z/?!]|\[[^\]]+\]:)/;
const LEADING_REVEAL_CUE_RE = /^([ \t]*(?:\[[a-z0-9_-]{1,24}\][ \t]+)*)\[reveal\](?:[ \t]+|$)/;

export interface RebuildOpts {
  kind?: BlockKind;
  label?: string | null;
  hasReveal?: boolean;
  roughPath?: string | null;
  underlayPath?: string | null;
  priorLeading?: string | null;
  priorTrailing?: string | null;
  metaOverride?: string[] | null;
  bodyOverride?: string;
}

export function formatRoughDest(path: string): string {
  if (!/[\s()<>]/.test(path)) return path;
  const escaped = path.replaceAll('<', '\\<').replaceAll('>', '\\>');
  return `<${escaped}>`;
}

export function blockHeadingLine(kind: BlockKind, label: string | null): string {
  const kindWord = kind === 'spread' ? 'Spread' : kind === 'blank' ? 'Blank' : 'Page';
  const suffix = label?.trim() ? ` — ${label.trim()}` : '';
  return `## ${kindWord}${suffix}`;
}

function parseExactRoughAlt(
  trimmed: string,
): 'rough' | 'rough_underlay' | 'prior_lead' | 'prior_trail' | null {
  const img = parseStandaloneImage(trimmed, 0, trimmed.length);
  if (!img) return null;
  if (img.alt === 'rough') return 'rough';
  if (img.alt === 'rough underlay') return 'rough_underlay';
  if (img.alt === 'prior rough (leading)') return 'prior_lead';
  if (img.alt === 'prior rough (trailing)') return 'prior_trail';
  return null;
}

export function stripHeadingAndRoughLines(raw: string): {
  metaLines: string[];
  restLines: string[];
  trailingBlank: boolean;
} {
  const trimmedRaw = raw.replace(/(?:\r?\n)+$/, '');
  const trailingBlank = /(?:\r?\n){2,}$/.test(raw);
  const rawLines = splitLines(trimmedRaw, 0);
  const mask = buildMask(trimmedRaw, rawLines, 0);
  const metaLines: string[] = [];
  const restLines: string[] = [];
  let seenPanel = false;
  let seenRough = false;
  let seenUnderlay = false;
  let seenLead = false;
  let seenTrail = false;
  for (let i = 1; i < rawLines.length; i++) {
    const ln = rawLines[i];
    const line = ln.text;
    const trimmed = line.trim();
    const masked = ln.from < mask.masked.length && mask.masked[ln.from] === 1;
    if (i === 1 && /^<!--\s*spread-meta\b/.test(trimmed)) {
      metaLines.push(line);
      continue;
    }
    if (!seenPanel && !masked) {
      if (parsePanelHeader(line) !== null) {
        seenPanel = true;
      } else {
        const roughKind = parseExactRoughAlt(trimmed);
        if (roughKind === 'rough' && !seenRough) {
          seenRough = true;
          continue;
        }
        if (roughKind === 'rough_underlay' && !seenUnderlay) {
          seenUnderlay = true;
          continue;
        }
        if (roughKind === 'prior_lead' && !seenLead) {
          seenLead = true;
          continue;
        }
        if (roughKind === 'prior_trail' && !seenTrail) {
          seenTrail = true;
          continue;
        }
      }
    }
    restLines.push(line);
  }
  while (restLines.length > 0 && restLines[0].trim() === '') {
    restLines.shift();
  }
  return { metaLines, restLines, trailingBlank };
}

function appendRoughLines(out: string[], block: PageBlock, opts: RebuildOpts): void {
  const rough = opts.roughPath !== undefined ? opts.roughPath : (block.rough?.path ?? null);
  const underlay = opts.underlayPath !== undefined ? opts.underlayPath : (block.rough_underlay?.path ?? null);
  const lead = opts.priorLeading !== undefined ? opts.priorLeading : (block.prior_rough_leading?.path ?? null);
  const trail = opts.priorTrailing !== undefined ? opts.priorTrailing : (block.prior_rough_trailing?.path ?? null);
  if (rough) out.push(`![rough](${formatRoughDest(rough)})`);
  if (underlay) out.push(`![rough underlay](${formatRoughDest(underlay)})`);
  if (lead) out.push(`![prior rough (leading)](${formatRoughDest(lead)})`);
  if (trail) out.push(`![prior rough (trailing)](${formatRoughDest(trail)})`);
}

function canPrefixRevealInline(text: string, masked: boolean): boolean {
  return (
    !masked &&
    text.trim().length > 0 &&
    !text.startsWith('    ') &&
    !text.startsWith('\t') &&
    parsePanelHeader(text) === null &&
    !FOOTNOTE_DEF_RE.test(text) &&
    !BLOCK_STRUCT_LINE_RE.test(text)
  );
}

function applyRevealCue(body: string, nl: string, hasReveal: boolean): string {
  const rawLines = body ? splitLines(body, 0) : [];
  const mask = body ? buildMask(body, rawLines, 0) : { masked: new Uint8Array(0), crossingSpans: [] };
  const lines = rawLines.map((l) => l.text);
  if (!hasReveal) {
    return rawLines
      .map((ln) => {
        if (ln.from < mask.masked.length && mask.masked[ln.from] === 1) return ln.text;
        let cur = ln.text;
        while (LEADING_REVEAL_CUE_RE.test(cur)) {
          const next = cur.replace(LEADING_REVEAL_CUE_RE, '$1');
          if (next === cur) break;
          cur = next;
        }
        return cur;
      })
      .join(nl);
  }
  const alreadyHas = rawLines.some(
    (ln) => !(ln.from < mask.masked.length && mask.masked[ln.from] === 1) && LEADING_REVEAL_CUE_RE.test(ln.text),
  );
  if (alreadyHas) return lines.join(nl);
  const panelIdx = rawLines.findIndex(
    (ln) => !(ln.from < mask.masked.length && mask.masked[ln.from] === 1) && parsePanelHeader(ln.text) !== null,
  );
  if (panelIdx >= 0) {
    const nextIdx = panelIdx + 1;
    const nextLn = rawLines[nextIdx];
    const nextMasked = nextLn !== undefined && nextLn.from < mask.masked.length && mask.masked[nextLn.from] === 1;
    if (nextLn !== undefined && canPrefixRevealInline(nextLn.text, nextMasked)) {
      lines[nextIdx] = `[reveal] ${lines[nextIdx]}`;
    } else {
      lines.splice(nextIdx, 0, '[reveal]');
    }
    return lines.join(nl);
  }
  return ['### Panel', '[reveal]', ...lines].join(nl);
}

export function rebuildBlockRaw(raw: string, block: PageBlock, nl: string, opts: RebuildOpts = {}): string {
  const { metaLines, restLines, trailingBlank } = stripHeadingAndRoughLines(raw);
  const kind = opts.kind ?? block.kind;
  const label = opts.label !== undefined ? opts.label : block.label;
  const effectiveMeta = opts.metaOverride !== undefined ? (opts.metaOverride ?? []) : metaLines;
  const out: string[] = [blockHeadingLine(kind, label), ...effectiveMeta];
  appendRoughLines(out, block, opts);
  let body = opts.bodyOverride !== undefined
    ? opts.bodyOverride.replace(/\r\n|\r|\n/g, nl).trimEnd()
    : restLines.join(nl).trimEnd();
  if (opts.hasReveal !== undefined && opts.hasReveal !== block.has_reveal && kind !== 'blank') {
    body = applyRevealCue(body, nl, opts.hasReveal);
  }
  if (body.trim().length > 0) {
    out.push('', body);
  }
  return out.join(nl) + (trailingBlank ? nl + nl : nl);
}

function splitStandardSpreadRoughs(
  priorLead: string | null,
  priorTrail: string | null,
  spreadRough: string | null,
  roughSide: string | null | undefined,
): { p1Rough: string | null; p1PreservedSpreadRough: string | null; p2Rough: string | null } {
  const roughOnTrailing = !priorLead && !priorTrail && roughSide === 'trailing';
  const p1Rough = priorLead ?? (roughOnTrailing ? null : spreadRough);
  const p1PreservedSpreadRough = priorLead && spreadRough && spreadRough !== p1Rough ? spreadRough : null;
  const p2Rough = priorTrail ?? (roughOnTrailing ? spreadRough : null);
  return { p1Rough, p1PreservedSpreadRough, p2Rough };
}

export function resolveSplitRoughs(block: PageBlock): {
  p1Rough: string | null;
  p1PreservedSpreadRough: string | null;
  p2Rough: string | null;
} {
  const priorLead = block.prior_rough_leading?.path || null;
  const priorTrail = block.prior_rough_trailing?.path || null;
  const spreadRough = block.rough?.path || null;
  if (priorTrail && !priorLead) {
    return { p1Rough: null, p1PreservedSpreadRough: spreadRough, p2Rough: priorTrail };
  }
  if (!priorLead && !priorTrail && isSketchPath(spreadRough)) {
    return { p1Rough: null, p1PreservedSpreadRough: spreadRough, p2Rough: null };
  }
  return splitStandardSpreadRoughs(priorLead, priorTrail, spreadRough, block.spread_meta?.rough_side);
}

export function hasStructuralRegression(prev: StoryboardDoc, next: StoryboardDoc): boolean {
  if (next.blocks.length !== prev.blocks.length) return true;
  if (next.diagnostics.length > prev.diagnostics.length) return true;
  return next.blocks.some((b, i) => b.critic_crosses_boundary && !prev.blocks[i]?.critic_crosses_boundary);
}
