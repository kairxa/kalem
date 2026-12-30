import { ensureSyntaxTree, language } from '@codemirror/language';
import { EditorSelection, type EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { proseLanguage, proseParser } from '../editor/dialect/parser';
import type { MarksMode } from '../editor/extensions/live';

export interface SceneMatch {
  from: number;
  to: number;
}

export interface SceneFindOptions {
  query: string;
  matchCase: boolean;
  wholeWord: boolean;
  marksMode: MarksMode;
}

const escapeRe = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function mergeRanges(ranges: SceneMatch[]): SceneMatch[] {
  if (ranges.length <= 1) return ranges;
  ranges.sort((a, b) => a.from - b.from || a.to - b.to);
  const out: SceneMatch[] = [ranges[0]];
  for (let i = 1; i < ranges.length; i++) {
    const prev = out[out.length - 1];
    const cur = ranges[i];
    if (cur.from <= prev.to) prev.to = Math.max(prev.to, cur.to);
    else out.push(cur);
  }
  return out;
}

const CRITIC_HIDDEN = new Set(['CriticComment', 'CriticDelete', 'CriticOld', 'CriticArrow', 'CriticMark']);

const INLINE_SYNTAX = new Set([
  'FootnoteReference',
  'FootnoteMark',
  'FootnoteLabel',
  'LinkMark',
  'LinkTitle',
  'EmphasisMark',
  'HeaderMark',
  'QuoteMark',
  'CodeMark',
  'StrikethroughMark',
]);

function isExcludedNode(name: string, parentName: string | undefined, grandParentName: string | undefined): boolean {
  if (CRITIC_HIDDEN.has(name) || INLINE_SYNTAX.has(name)) return true;
  if (name === 'URL' && parentName !== 'Autolink') return true;
  if (name === 'ListMark' && grandParentName === 'BulletList') return true;
  return false;
}

function excludedRanges(state: EditorState): SceneMatch[] {
  const ranges: SceneMatch[] = [];
  const doc = state.doc;
  const parsed = state.facet(language) === proseLanguage ? ensureSyntaxTree(state, doc.length, 50) : null;
  const tree = parsed && parsed.length >= doc.length ? parsed : proseParser.parse(doc.toString());
  tree.iterate({
    enter(node) {
      const parent = node.node.parent;
      if (isExcludedNode(node.name, parent?.name, parent?.parent?.name)) {
        ranges.push({ from: node.from, to: node.to });
        return false;
      }
    },
  });
  return mergeRanges(ranges);
}

function overlapsExcluded(from: number, to: number, excluded: readonly SceneMatch[], cursor: { i: number }): boolean {
  while (cursor.i < excluded.length && excluded[cursor.i].to <= from) cursor.i++;
  return cursor.i < excluded.length && excluded[cursor.i].from < to && excluded[cursor.i].to > from;
}

export function computeSceneMatches(state: EditorState, opts: SceneFindOptions): SceneMatch[] {
  if (!opts.query) return [];
  const body = escapeRe(opts.query);
  const pattern = opts.wholeWord ? `(?<![\\p{L}\\p{N}_])${body}(?![\\p{L}\\p{N}_])` : body;
  const re = new RegExp(pattern, opts.matchCase ? 'gu' : 'giu');
  const text = state.doc.toString();
  const excluded = excludedRanges(state);
  const cursor = { i: 0 };
  const matches: SceneMatch[] = [];
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (!m[0].length) {
      re.lastIndex++;
      continue;
    }
    const from = m.index;
    const to = from + m[0].length;
    if (!overlapsExcluded(from, to, excluded, cursor)) matches.push({ from, to });
  }
  return matches;
}

export function replaceAllChanges(matches: readonly SceneMatch[], replacement: string): { from: number; to: number; insert: string }[] {
  return matches.map((m) => ({ from: m.from, to: m.to, insert: replacement }));
}

export function applyReplaceOne(view: EditorView, match: SceneMatch, replacement: string): void {
  const len = view.state.doc.length;
  if (match.from < 0 || match.to > len || match.from > match.to) return;
  view.dispatch({
    changes: { from: match.from, to: match.to, insert: replacement },
    selection: EditorSelection.cursor(match.from + replacement.length),
    effects: EditorView.scrollIntoView(match.from, { y: 'center' }),
  });
}

export function applyReplaceAll(view: EditorView, opts: SceneFindOptions, replacement: string): number {
  const fresh = computeSceneMatches(view.state, opts);
  if (!fresh.length) return 0;
  view.dispatch({ changes: replaceAllChanges(fresh, replacement) });
  return fresh.length;
}

export function scrollMatchIntoView(view: EditorView, from: number): void {
  if (from < 0 || from > view.state.doc.length) return;
  view.dispatch({ effects: EditorView.scrollIntoView(from, { y: 'center' }) });
}

export function selectMatchAndFocus(view: EditorView, match: SceneMatch): void {
  const len = view.state.doc.length;
  if (match.from >= 0 && match.to <= len && match.from <= match.to) {
    view.dispatch({
      selection: EditorSelection.range(match.from, match.to),
      effects: EditorView.scrollIntoView(match.from, { y: 'center' }),
    });
  }
  view.focus();
}
