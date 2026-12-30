import { syntaxTree } from '@codemirror/language';
import type { SyntaxNode } from '@lezer/common';
import { Facet, Prec, type EditorState, type Extension, type Range } from '@codemirror/state';
import { closeHoverTooltips, Decoration, EditorView, hoverTooltip, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { buildMatcher, type Matcher } from '../../codex/matcher';
import { isMobileOs } from '../../platform';
import { imeSafeDecorations } from '../ime';
import { projectBaseOnly, splitProjectedSegments } from '../dialect/furigana';

type CodexMarkKind = string;

export interface CodexMarkEntry {
  id: string;
  kind: CodexMarkKind;
  ink: string;
}

export type CodexHoverRender = (entryId: string, dom: HTMLElement, close: () => void) => () => void;

export interface CodexData {
  matcher: Matcher;
  entries: ReadonlyMap<string, CodexMarkEntry>;
  hover?: CodexHoverRender;
}

export interface CaretMention {
  entryId: string;
  from: number;
  to: number;
  line: number;
}

const EMPTY_CODEX: CodexData = { matcher: buildMatcher([]), entries: new Map() };

const codexData = Facet.define<CodexData, CodexData>({
  combine: (values) => values[0] ?? EMPTY_CODEX,
});

const markCache = new WeakMap<CodexData, Map<string, Decoration>>();

function markOf(data: CodexData, id: string): Decoration {
  let marks = markCache.get(data);
  if (!marks) markCache.set(data, (marks = new Map()));
  let mark = marks.get(id);
  if (!mark) {
    const entry = data.entries.get(id);
    mark = Decoration.mark({
      class: 'cm-codex-mention',
      attributes: { 'data-entry-id': id, 'data-kind': entry?.kind ?? 'character', style: `--cx: var(--${entry?.ink ?? 'kaki'})` },
      entryId: id,
    });
    marks.set(id, mark);
  }
  return mark;
}

const LINKISH = /\]\(|\]:|<|:\/\/|www\.|@/;
const NO_MARKS = new Set(['URL', 'LinkTitle']);
const LINKS = new Set(['Link', 'Image', 'LinkReference']);
const CRITIC_SPANS = new Set(['CriticComment', 'CriticDelete', 'CriticSubstitute']);

function lineSkipFlags(state: EditorState, line: { from: number; text: string }): { link: boolean; critic: boolean } {
  let link = LINKISH.test(line.text);
  let critic = line.text.includes('{') || line.text.includes('}');
  if (link && critic) return { link, critic };
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(line.from, 1); n; n = n.parent) {
    if (!link && LINKS.has(n.name) && n.from < line.from) link = true;
    if (!critic && CRITIC_SPANS.has(n.name) && n.from < line.from) critic = true;
    if (link && critic) break;
  }
  return { link, critic };
}

function linkSkips(state: EditorState, from: number, to: number): [number, number][] {
  const skips: [number, number][] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(node) {
      if (NO_MARKS.has(node.name)) {
        skips.push([node.from, node.to]);
        return false;
      }
    },
  });
  return skips;
}

function criticSkips(state: EditorState, from: number, to: number): [number, number][] {
  const skips: [number, number][] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(node) {
      if (node.name === 'CriticComment' || node.name === 'CriticDelete') {
        skips.push([node.from + 3, node.to - 3]);
        return false;
      }
      if (node.name === 'CriticOld') {
        skips.push([node.from, node.to]);
        return false;
      }
    },
  });
  return skips;
}

function matchLines(view: { state: EditorState }, data: CodexData, first: number, last: number, out: Range<Decoration>[]): void {
  const doc = view.state.doc;
  for (let n = first; n <= last; n++) {
    const line = doc.line(n);
    const flags = lineSkipFlags(view.state, line);
    const links = flags.link ? linkSkips(view.state, line.from, line.to) : null;
    const critic = flags.critic ? criticSkips(view.state, line.from, line.to) : null;
    const skips = links && critic ? [...links, ...critic] : (links ?? critic);
    const hasRuby = line.text.includes('{') && line.text.includes('|');
    if (!hasRuby) {
      for (const m of data.matcher.matchAll(line.text, line.from)) {
        if (skips?.some(([a, b]) => m.start < b && m.end > a)) continue;
        out.push(markOf(data, m.entryId).range(m.start, m.end));
      }
      continue;
    }
    const proj = projectBaseOnly(line.text);
    for (const m of data.matcher.matchAll(proj.text, 0)) {
      if (m.end <= m.start || m.end > proj.origEnd.length) continue;
      const origFrom = line.from + proj.origStart[m.start];
      const origTo = line.from + proj.origEnd[m.end - 1];
      if (skips?.some(([a, b]) => origFrom < b && origTo > a)) continue;
      const deco = markOf(data, m.entryId);
      for (const [sFrom, sTo] of splitProjectedSegments(proj, m.start, m.end, line.from)) {
        out.push(deco.range(sFrom, sTo));
      }
    }
  }
}

export function buildCodex(view: EditorView): DecorationSet {
  const data = view.state.facet(codexData);
  if (!data.matcher.regexp) return Decoration.none;
  const doc = view.state.doc;
  const out: Range<Decoration>[] = [];
  let prev = 0;
  for (const { from, to } of view.visibleRanges) {
    const first = Math.max(doc.lineAt(from).number, prev + 1);
    const last = doc.lineAt(to).number;
    if (first > last) continue;
    matchLines(view, data, first, last, out);
    prev = last;
  }
  return Decoration.set(out);
}

function patchCodex(u: ViewUpdate, mapped: DecorationSet): DecorationSet {
  const data = u.state.facet(codexData);
  if (!data.matcher.regexp) return Decoration.none;
  const doc = u.state.doc;
  const spans: [number, number][] = [];
  u.changes.iterChangedRanges((_fromA, _toA, fromB, toB) => {
    spans.push([doc.lineAt(fromB).number, doc.lineAt(toB).number]);
  });
  let set = mapped;
  let done = 0;
  for (const [a, b] of spans) {
    const first = Math.max(a, done + 1);
    if (first > b) continue;
    done = b;
    const add: Range<Decoration>[] = [];
    matchLines(u, data, first, b, add);
    set = set.update({ filter: () => false, filterFrom: doc.line(first).from, filterTo: doc.line(b).to, add });
  }
  return set;
}

export const codexMarks = imeSafeDecorations(buildCodex, {
  needsRebuild: (u) =>
    u.viewportChanged ||
    u.startState.facet(codexData) !== u.state.facet(codexData) ||
    (!u.docChanged && syntaxTree(u.startState) !== syntaxTree(u.state)),
  patch: patchCodex,
});

export function codexRanges(view: EditorView): DecorationSet {
  return view.plugin(codexMarks)?.decorations ?? Decoration.none;
}

export function caretMention(view: EditorView): CaretMention | null {
  const head = view.state.selection.main.head;
  const line = view.state.doc.lineAt(head);
  let under: CaretMention | null = null;
  let before: CaretMention | null = null;
  let first: CaretMention | null = null;
  codexRanges(view).between(line.from, line.to, (from, to, deco) => {
    if (to < line.from || from > line.to) return;
    const m = { entryId: deco.spec.entryId as string, from, to, line: line.number };
    first ??= m;
    if (from <= head && head <= to) under ??= m;
    else if (to <= head) before = m;
  });
  return under ?? before ?? first;
}

function markAt(view: EditorView, pos: number, side: -1 | 1): { from: number; to: number; id: string } | null {
  let hit: { from: number; to: number; id: string } | null = null;
  codexRanges(view).between(pos, pos, (from, to, deco) => {
    if ((side < 0 ? from < pos : from <= pos) && (side > 0 ? to > pos : to >= pos)) {
      hit = { from, to, id: deco.spec.entryId as string };
      return false;
    }
  });
  return hit;
}

export function mentionAt(view: EditorView, pos: number): CaretMention | null {
  const hit = markAt(view, pos, 1) ?? markAt(view, pos, -1);
  return hit ? { entryId: hit.id, from: hit.from, to: hit.to, line: view.state.doc.lineAt(hit.from).number } : null;
}

let marginShows: (entryId: string) => boolean = () => false;

export function setMarginShows(fn: (entryId: string) => boolean): () => void {
  marginShows = fn;
  return () => {
    if (marginShows === fn) marginShows = () => false;
  };
}

let lastPointerType = isMobileOs() ? 'touch' : 'mouse';
if (isMobileOs() && typeof document !== 'undefined') {
  const trackPointer = (e: PointerEvent) => {
    if (e.pointerType) lastPointerType = e.pointerType;
  };
  document.addEventListener('pointerdown', trackPointer, { capture: true, passive: true });
  document.addEventListener('pointermove', trackPointer, { capture: true, passive: true });
}

const codexHover = hoverTooltip(
  (view, pos, side) => {
    if (isMobileOs()) {
      if (lastPointerType !== 'mouse') return null;
      const root = typeof document !== 'undefined' ? document.documentElement.dataset : null;
      if (root && (root.mobileForm !== 'tablet-land' || root.mobileCodex === 'open')) return null;
    }
    const render = view.state.facet(codexData).hover;
    const hit = render ? markAt(view, pos, side) : null;
    if (!render || !hit || marginShows(hit.id)) return null;
    return {
      pos: hit.from,
      end: hit.to,
      above: false,
      create(v) {
        const dom = document.createElement('div');
        dom.className = 'cm-codex-hover-host';
        const destroy = render(hit.id, dom, () => v.dispatch({ effects: closeHoverTooltips }));
        return { dom, destroy, offset: { x: 0, y: 6 } };
      },
    };
  },
  { hoverTime: 300, hideOn: (tr) => tr.docChanged || !!tr.selection },
);

type CaretListener = (view: EditorView, mention: CaretMention | null) => void;
const caretListeners = new Set<CaretListener>();

export function onCaretMention(fn: CaretListener): () => void {
  caretListeners.add(fn);
  return () => caretListeners.delete(fn);
}

const caretWatch = EditorView.updateListener.of((u) => {
  if (!caretListeners.size) return;
  const changed = u.selectionSet || u.docChanged || u.viewportChanged || u.geometryChanged || u.startState.facet(codexData) !== u.state.facet(codexData);
  if (!changed) return;
  const m = caretMention(u.view);
  for (const fn of caretListeners) fn(u.view, m);
});

export function codexExtension(data: CodexData): Extension {
  return [codexData.of(data), Prec.lowest(codexMarks), codexHover, caretWatch];
}
