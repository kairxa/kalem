import { syntaxTree } from '@codemirror/language';
import type { EditorState, Text } from '@codemirror/state';
import type { SyntaxNode, Tree } from '@lezer/common';
import { comicMode, isRoughImageSpot } from './comicMode';

export const BLANK = /^[ \t]*$/;

export interface ImageSpot {
  lineFrom: number;
  lineTo: number;
  from: number;
  to: number;
  altFrom: number;
  altTo: number;
  src: string;
}

function spotOf(state: EditorState, para: SyntaxNode): ImageSpot | null {
  const img = para.firstChild;
  if (!img || img.name !== 'Image' || img.nextSibling) return null;
  const doc = state.doc;
  const line = doc.lineAt(para.from);
  if (para.to > line.to) return null;
  if (line.text.slice(0, img.from - line.from).trim() || line.text.slice(img.to - line.from).trim()) return null;
  const marks: SyntaxNode[] = [];
  let url: SyntaxNode | null = null;
  for (let c = img.firstChild; c; c = c.nextSibling) {
    if (c.name === 'LinkMark') marks.push(c);
    else if (c.name === 'URL') url = c;
  }
  if (!url || marks.length < 2) return null;
  return {
    lineFrom: line.from,
    lineTo: line.to,
    from: img.from,
    to: img.to,
    altFrom: marks[0].to,
    altTo: marks[1].from,
    src: doc.sliceString(url.from, url.to),
  };
}

function imageParagraphAt(text: string, tree: Tree, at: number): SyntaxNode | null {
  let k = at - 1;
  while (k >= 0 && (text[k] === ' ' || text[k] === '\t')) k--;
  if (k >= 0 && text[k] !== '\n') return null;
  let img: SyntaxNode | null = tree.resolveInner(at, 1);
  while (img && img.name !== 'Image' && img.from === at) img = img.parent;
  const para = img?.name === 'Image' ? img.parent : null;
  return para && para.name === 'Paragraph' && para.parent?.name === 'Document' ? para : null;
}

const spotsCache = new WeakMap<EditorState, ImageSpot[]>();

export function findImages(state: EditorState): ImageSpot[] {
  const cached = spotsCache.get(state);
  if (cached) return cached;
  const out: ImageSpot[] = [];
  const text = state.doc.toString();
  const tree = syntaxTree(state);
  const isComic = state.facet(comicMode);
  for (let at = text.indexOf('!['); at >= 0; at = text.indexOf('![', at + 2)) {
    const para = imageParagraphAt(text, tree, at);
    if (!para) continue;
    const spot = spotOf(state, para);
    if (!spot || spot.from !== at) continue;
    if (isComic && isRoughImageSpot(state.doc.sliceString(spot.altFrom, spot.altTo), spot.src)) continue;
    out.push(spot);
  }
  spotsCache.set(state, out);
  return out;
}

export function imageOnLine(state: EditorState, lineFrom: number): ImageSpot | null {
  return findImages(state).find((s) => s.lineFrom === lineFrom) ?? null;
}

export function imageNextTo(state: EditorState, n: number, dir: 1 | -1): ImageSpot | null {
  const doc = state.doc;
  let k = n + dir;
  while (k >= 1 && k <= doc.lines && BLANK.test(doc.line(k).text)) k += dir;
  if (k < 1 || k > doc.lines) return null;
  return imageOnLine(state, doc.line(k).from);
}

export function deleteImageRange(doc: Text, spot: ImageSpot): { from: number; to: number } {
  const n = doc.lineAt(spot.lineFrom).number;
  const isBlank = (k: number) => k >= 1 && k <= doc.lines && BLANK.test(doc.line(k).text);
  if (isBlank(n + 1) && n + 2 <= doc.lines) return { from: spot.lineFrom, to: doc.line(n + 2).from };
  if (isBlank(n - 1)) return { from: n - 1 > 1 ? doc.line(n - 1).from - 1 : doc.line(n - 1).from, to: spot.lineTo };
  if (n < doc.lines) return { from: spot.lineFrom, to: doc.line(n + 1).from };
  return { from: n > 1 ? spot.lineFrom - 1 : spot.lineFrom, to: spot.lineTo };
}

export function captionText(alt: string): string {
  return alt.replace(/\\([!-/:-@[-`{-~])/g, '$1');
}

export function escapeCaption(text: string): string {
  return text.replace(/[\\[\]]/g, '\\$&');
}

export function fileOf(src: string, asset: string | null): string {
  const raw = (asset ?? src.replace(/^<|>$/g, '').split(/[?#]/)[0]).split('/').pop() ?? '';
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}
