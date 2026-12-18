import { Facet, StateField, type EditorState, type Extension, type Text, type Transaction } from '@codemirror/state';
import type { SyntaxNode } from '@lezer/common';
import { resolveAsset } from '../../assets';

export const comicMode = Facet.define<boolean, boolean>({
  combine: (values) => values.some(Boolean),
});

export const COMIC_MODE_ON: Extension = comicMode.of(true);
export const COMIC_MODE_OFF: Extension = [];
export const NO_PARAGRAPHS: Extension = [];
export const ROUGH_DIRECTIVE_RE = /^!\[(rough|rough underlay|prior rough \((?:leading|trailing)\))\]\(([^)\n]+)\)\s*$/;

const ROUGH_LINK_RE = /!\[[^\]]*\]\(([^)\n]+)\)/g;

function collectLineRoughs(text: string, out: Set<string>): void {
  if (!text.includes('_assets/roughs/')) return;
  ROUGH_LINK_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = ROUGH_LINK_RE.exec(text)) !== null) {
    const resolved = resolveAsset('', m[1]);
    if (resolved && resolved.startsWith('_assets/roughs/')) out.add(resolved);
  }
}

function scanDocRoughs(doc: Text): Set<string> {
  const out = new Set<string>();
  for (let i = 1; i <= doc.lines; i++) {
    collectLineRoughs(doc.line(i).text, out);
  }
  return out;
}

export const pinnedRoughsField = StateField.define<ReadonlySet<string>>({
  create(state) {
    return scanDocRoughs(state.doc);
  },
  update(value, tr: Transaction) {
    if (!tr.docChanged) return value;
    let next: Set<string> | null = null;
    const doc = tr.state.doc;
    tr.changes.iterChangedRanges((_fromA, _toA, fromB, toB) => {
      const startLine = doc.lineAt(fromB).number;
      const endLine = doc.lineAt(toB).number;
      for (let ln = startLine; ln <= endLine; ln++) {
        const text = doc.line(ln).text;
        if (!text.includes('_assets/roughs/')) continue;
        if (!next) next = new Set(value);
        collectLineRoughs(text, next);
      }
    });
    return next ?? value;
  },
});

export function isRoughImageSpot(alt: string, src: string): boolean {
  const trimmed = alt.trim().toLowerCase();
  if (
    trimmed === 'rough' ||
    trimmed === 'rough underlay' ||
    trimmed === 'prior rough (leading)' ||
    trimmed === 'prior rough (trailing)'
  ) {
    return true;
  }
  const resolved = resolveAsset('', src);
  return Boolean(resolved && resolved.startsWith('_assets/roughs/'));
}

const SHOT_CUE_TOKEN_RE = /^[a-z0-9_-]{1,24}$/;

const SHOT_CUE_FORBIDDEN_ANCESTORS = new Set([
  'CriticInsert',
  'CriticDelete',
  'CriticSubstitute',
  'CriticComment',
  'CriticHighlight',
  'FencedCode',
  'CodeBlock',
  'HTMLBlock',
  'CommentBlock',
  'ATXHeading1',
  'ATXHeading2',
  'ATXHeading3',
  'ATXHeading4',
  'ATXHeading5',
  'ATXHeading6',
  'SetextHeading1',
  'SetextHeading2',
]);

export function leadingShotCueRanges(lineText: string): Array<[number, number]> {
  const out: Array<[number, number]> = [];
  let i = 0;
  const len = lineText.length;
  while (i < len && (lineText[i] === ' ' || lineText[i] === '\t')) i++;
  while (i < len && lineText[i] === '[') {
    const close = lineText.indexOf(']', i + 1);
    if (close === -1) break;
    const token = lineText.slice(i + 1, close);
    const after = close + 1;
    if (!SHOT_CUE_TOKEN_RE.test(token)) break;
    if (after < len && lineText[after] !== ' ' && lineText[after] !== '\t') break;
    out.push([i, after]);
    i = after;
    while (i < len && (lineText[i] === ' ' || lineText[i] === '\t')) i++;
  }
  return out;
}

export function isComicShotCueLink(state: EditorState, node: SyntaxNode): boolean {
  if (!state.facet(comicMode) || node.name !== 'Link') return false;
  if (node.getChild('URL') || node.getChild('LinkLabel')) return false;
  if (node.getChildren('LinkMark').length !== 2) return false;
  for (let p = node.parent; p; p = p.parent) {
    if (SHOT_CUE_FORBIDDEN_ANCESTORS.has(p.name)) return false;
  }
  const line = state.doc.lineAt(node.from);
  if (node.to > line.to) return false;
  const relFrom = node.from - line.from;
  const relTo = node.to - line.from;
  for (const [a, b] of leadingShotCueRanges(line.text)) {
    if (a === relFrom && b === relTo) return true;
  }
  return false;
}
