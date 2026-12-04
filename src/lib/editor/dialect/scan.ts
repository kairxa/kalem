import { TreeFragment, type Tree } from '@lezer/common';
import { CRITIC_KIND } from './critic';
import { proseParser } from './parser';
import type { CriticSpan, DialectScan, FootnoteDef, FootnoteRef } from './types';

export type { CriticSpan, DialectScan } from './types';

const OPAQUE = new Set(['FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock', 'InlineCode', 'Comment', 'ProcessingInstruction', 'CriticComment']);

let lastRaw = '';
let lastSrc = '';
let lastTree: Tree | null = null;
let lastScan: DialectScan | null = null;

function diffRange(a: string, b: string): { fromA: number; toA: number; fromB: number; toB: number } {
  let start = 0;
  const min = Math.min(a.length, b.length);
  while (start < min && a.charCodeAt(start) === b.charCodeAt(start)) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a.charCodeAt(endA - 1) === b.charCodeAt(endB - 1)) {
    endA--;
    endB--;
  }
  return { fromA: start, toA: endA, fromB: start, toB: endB };
}

export function collectDialect(tree: Tree, slice: (from: number, to: number) => string, from = 0, to = tree.length, trimEnd?: (pos: number) => number): DialectScan {
  const critic: CriticSpan[] = [];
  const refs: FootnoteRef[] = [];
  const defs: FootnoteDef[] = [];
  tree.iterate({
    from,
    to,
    enter(n) {
      const kind = CRITIC_KIND[n.name];
      if (kind) {
        const span: CriticSpan = { kind, from: n.from, to: n.to, innerFrom: n.from + 3, innerTo: n.to - 3 };
        if (kind === 'substitute') span.arrow = n.node.getChild('CriticArrow')?.from;
        critic.push(span);
        return kind !== 'comment';
      }
      if (n.name === 'FootnoteReference') {
        refs.push({ label: slice(n.from + 2, n.to - 1), from: n.from, to: n.to, defined: false });
        return false;
      }
      if (n.name === 'FootnoteDefinition') {
        const label = n.node.getChild('FootnoteLabel');
        const marks = n.node.getChildren('FootnoteMark');
        if (!label || marks.length < 2) return;
        const end = trimEnd ? trimEnd(n.to) : n.to;
        const markTo = marks[1].to;
        const textFrom = Math.min(end, slice(markTo, markTo + 1) === ' ' ? markTo + 1 : markTo);
        defs.push({ label: slice(label.from, label.to), from: n.from, to: end, textFrom, textTo: end });
        return;
      }
      if (OPAQUE.has(n.name)) return false;
    },
  });
  const defined = new Set(defs.map((d) => d.label));
  for (const r of refs) r.defined = defined.has(r.label);
  return { critic, refs, defs };
}

function cloneScan(scan: DialectScan): DialectScan {
  return {
    critic: scan.critic.map((s) => ({ ...s })),
    refs: scan.refs.map((r) => ({ ...r })),
    defs: scan.defs.map((d) => ({ ...d })),
  };
}

export function scanDialect(text: string): DialectScan {
  if (lastScan !== null && text === lastRaw) return cloneScan(lastScan);
  const src = text.includes('\r') ? text.replace(/\r(?=\n)/g, ' ') : text;
  let tree: Tree;
  if (lastTree !== null && lastSrc.length >= 4096 && src.length >= 4096) {
    const change = diffRange(lastSrc, src);
    const spanA = change.toA - change.fromA;
    const spanB = change.toB - change.fromB;
    if (spanA * 2 < lastSrc.length && spanB * 2 < src.length) {
      const fragments = TreeFragment.applyChanges(TreeFragment.addTree(lastTree), [change]);
      tree = proseParser.parse(src, fragments);
    } else {
      tree = proseParser.parse(src);
    }
  } else {
    tree = proseParser.parse(src);
  }
  const trimEnd = (pos: number) => {
    while (pos > 0 && text.charCodeAt(pos - 1) === 13) pos--;
    return pos;
  };
  const scan = collectDialect(tree, (a, b) => text.slice(a, b), 0, tree.length, trimEnd);
  lastRaw = text;
  lastSrc = src;
  lastTree = tree;
  lastScan = scan;
  return cloneScan(scan);
}
