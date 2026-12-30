import { syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { proseParser } from '../editor/dialect/parser';
import { dialectFull } from '../editor/dialect/state';
import { activeParagraph } from '../editor/extensions/focus';
import { continuationEnd } from '../editor/footnotes';

interface SpanReplacement {
  from: number;
  to: number;
  text: string;
}

const MARK_NODES = new Set([
  'HeaderMark',
  'QuoteMark',
  'EmphasisMark',
  'StrikethroughMark',
  'CodeMark',
  'ListMark',
  'LinkMark',
  'LinkTitle',
  'LinkLabel',
  'HorizontalRule',
  'FencedCode',
  'Comment',
  'CommentBlock',
  'HTMLTag',
  'FuriganaMark',
  'FuriganaReading',
]);

const NAMED_ENTITIES: Readonly<Record<string, string>> = {
  nbsp: ' ',
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  mdash: '\u2014',
  ndash: '\u2013',
  hellip: '\u2026',
  lsquo: '\u2018',
  rsquo: '\u2019',
  ldquo: '\u201C',
  rdquo: '\u201D',
};

function isValidScalar(cp: number): boolean {
  return cp > 0 && cp <= 0x10ffff && (cp < 0xd800 || cp > 0xdfff);
}

function decodeHtmlEntities(raw: string): string {
  if (!raw.includes('&')) return raw;
  return raw.replace(/&(?:#[xX]([0-9a-fA-F]{1,6})|#([0-9]{1,7})|([a-zA-Z]{2,10}));/g, (full, hex, dec, name) => {
    if (hex) {
      const cp = Number.parseInt(hex, 16);
      return isValidScalar(cp) ? String.fromCodePoint(cp) : full;
    }
    if (dec) {
      const cp = Number.parseInt(dec, 10);
      return isValidScalar(cp) ? String.fromCodePoint(cp) : full;
    }
    if (name && Object.hasOwn(NAMED_ENTITIES, name)) {
      return NAMED_ENTITIES[name]!;
    }
    return full;
  });
}

function pushHtmlBlockTagExclusions(raw: string, baseOffset: number, ops: SpanReplacement[]): void {
  const tokenRe = /<!--[\s\S]*?-->|<\/?[a-zA-Z][a-zA-Z0-9-]*(?:\s+(?:"[^"]*"|'[^']*'|[^<>'"])*)?\/?>/g;
  for (const m of raw.matchAll(tokenRe)) {
    if (m.index !== undefined) {
      ops.push({ from: baseOffset + m.index, to: baseOffset + m.index + m[0].length, text: '' });
    }
  }
}

function collectExclusions(state: EditorState): SpanReplacement[] {
  const docStr = state.doc.toString();
  const len = state.doc.length;
  const fullTree = syntaxTree(state).length >= len ? syntaxTree(state) : proseParser.parse(docStr);
  const dialect = dialectFull(state);
  const ops: SpanReplacement[] = [];

  for (const c of dialect.critic) {
    if (c.kind === 'comment' || c.kind === 'delete') {
      ops.push({ from: c.from, to: c.to, text: '' });
    } else if (c.kind === 'insert' || c.kind === 'highlight') {
      ops.push({ from: c.from, to: c.innerFrom, text: '' });
      ops.push({ from: c.innerTo, to: c.to, text: '' });
    } else if (c.kind === 'substitute') {
      const newStart = c.arrow !== undefined ? c.arrow + 2 : c.innerTo;
      ops.push({ from: c.from, to: newStart, text: '' });
      ops.push({ from: c.innerTo, to: c.to, text: '' });
    }
  }
  for (const ref of dialect.refs) {
    ops.push({ from: ref.from, to: ref.to, text: '' });
  }
  for (const def of dialect.defs) {
    ops.push({ from: def.from, to: continuationEnd(state.doc, def.to), text: '' });
  }

  fullTree.iterate({
    enter(node) {
      if (node.name === 'Image') {
        ops.push({ from: node.from, to: node.to, text: '' });
        return false;
      }
      if (node.name === 'URL') {
        const parentName = node.node.parent?.name;
        if (parentName === 'Link' || parentName === 'Image') {
          ops.push({ from: node.from, to: node.to, text: '' });
        }
        return false;
      }
      if (node.name === 'HardBreak') {
        const raw = state.doc.sliceString(node.from, node.to);
        if (raw.startsWith('\\')) {
          ops.push({ from: node.from, to: node.from + 1, text: '' });
        }
        return false;
      }
      if (node.name === 'Escape' && node.to - node.from === 2) {
        ops.push({ from: node.from, to: node.from + 1, text: '' });
        return false;
      }
      if (node.name === 'HTMLBlock') {
        pushHtmlBlockTagExclusions(state.doc.sliceString(node.from, node.to), node.from, ops);
        return false;
      }
      if (MARK_NODES.has(node.name)) {
        ops.push({ from: node.from, to: node.to, text: '' });
        return false;
      }
      return undefined;
    },
  });

  ops.sort((a, b) => a.from - b.from || b.to - a.to);
  const merged: SpanReplacement[] = [];
  for (const op of ops) {
    if (op.from >= op.to) continue;
    const last = merged.at(-1);
    if (last && op.from <= last.to) {
      if (op.to > last.to) last.to = op.to;
      continue;
    }
    merged.push({ ...op });
  }
  return merged;
}

function extractQuoteRange(state: EditorState, rangeFrom: number, rangeTo: number): string {
  const from = Math.max(0, Math.min(rangeFrom, state.doc.length));
  const to = Math.max(from, Math.min(rangeTo, state.doc.length));
  if (from === to) return '';

  const exclusions = collectExclusions(state);
  let cursor = from;
  let out = '';
  for (const ex of exclusions) {
    if (ex.to <= from) continue;
    if (ex.from >= to) break;
    if (ex.from > cursor) {
      out += state.doc.sliceString(cursor, Math.min(ex.from, to));
    }
    cursor = Math.max(cursor, Math.min(ex.to, to));
  }
  if (cursor < to) {
    out += state.doc.sliceString(cursor, to);
  }
  return decodeHtmlEntities(out)
    .replace(/\r\n/g, '\n')
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n[ \t]+/g, '\n')
    .replace(/[ \t]{2,}/g, ' ')
    .replace(/[ \t]+([,.;:!?])/g, '$1')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

export function extractQuoteText(state: EditorState, from?: number, to?: number): string {
  if (from !== undefined && to !== undefined) return extractQuoteRange(state, from, to);
  const sel = state.selection.main;
  if (!sel.empty) return extractQuoteRange(state, sel.from, sel.to);
  const [first, last] = activeParagraph(state);
  return extractQuoteRange(state, state.doc.line(first).from, state.doc.line(last).to);
}
