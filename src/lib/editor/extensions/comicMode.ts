import { Facet, StateField, type Extension, type Text, type Transaction } from '@codemirror/state';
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
