import { ensureSyntaxTree, language } from '@codemirror/language';
import { EditorSelection, type EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { proseLanguage, proseParser } from '../editor/dialect/parser';
import {
  crossesRubyBoundary,
  isValidFuriganaPart,
  MAX_BASE_CHARS,
  projectBaseOnly,
  touchesRuby,
} from '../editor/dialect/furigana';
import type { MarksMode } from '../editor/extensions/live';

export interface SceneMatch {
  from: number;
  to: number;
  inReading?: boolean;
  crossesRubyBoundary?: boolean;
  touchesRuby?: boolean;
}

export interface SceneReplaceAllResult {
  replaced: number;
  skippedRubyBoundary: number;
  touchesRuby: boolean;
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
  const proj = projectBaseOnly(text);
  const matches: SceneMatch[] = [];

  if (!proj.spans.length) {
    const cursor = { i: 0 };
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

  const cursor = { i: 0 };
  for (let m = re.exec(proj.text); m; m = re.exec(proj.text)) {
    if (!m[0].length) {
      re.lastIndex++;
      continue;
    }
    const pStart = m.index;
    const pEnd = pStart + m[0].length;
    const from = proj.origStart[pStart];
    const to = proj.origEnd[pEnd - 1];
    if (!overlapsExcluded(from, to, excluded, cursor)) {
      matches.push({
        from,
        to,
        crossesRubyBoundary: crossesRubyBoundary(proj, pStart, pEnd),
        touchesRuby: touchesRuby(proj, pStart, pEnd),
      });
    }
  }

  const readingCursor = { i: 0 };
  for (const sp of proj.spans) {
    const readRe = new RegExp(pattern, opts.matchCase ? 'gu' : 'giu');
    for (let m = readRe.exec(sp.reading); m; m = readRe.exec(sp.reading)) {
      if (!m[0].length) {
        readRe.lastIndex++;
        continue;
      }
      const from = sp.readingFrom + m.index;
      const to = from + m[0].length;
      if (!overlapsExcluded(from, to, excluded, readingCursor)) {
        matches.push({ from, to, inReading: true, crossesRubyBoundary: true, touchesRuby: true });
      }
    }
  }
  matches.sort((a, b) => a.from - b.from || a.to - b.to);
  return matches;
}

export function isSafeSceneReplace(
  docText: string,
  match: SceneMatch,
  replacement: string,
  proj?: ReturnType<typeof projectBaseOnly>,
): boolean {
  if (match.inReading || match.crossesRubyBoundary) return false;
  if (!match.touchesRuby) return true;
  const p = proj ?? projectBaseOnly(docText);
  const sp = p.spans.find((s) => match.from >= s.baseFrom && match.to <= s.baseTo);
  if (!sp) return false;
  const nextBase = docText.slice(sp.baseFrom, match.from) + replacement + docText.slice(match.to, sp.baseTo);
  return isValidFuriganaPart(nextBase, MAX_BASE_CHARS) && !/^(?:--|\+\+|~~|==|>>)/.test(nextBase);
}

export function replaceAllChanges(matches: readonly SceneMatch[], replacement: string): { from: number; to: number; insert: string }[] {
  return matches.map((m) => ({ from: m.from, to: m.to, insert: replacement }));
}

export function applyReplaceOne(view: EditorView, match: SceneMatch, replacement: string): { replaced: boolean; skippedRubyBoundary: boolean; touchesRuby: boolean } {
  const len = view.state.doc.length;
  if (match.from < 0 || match.to > len || match.from > match.to) {
    return { replaced: false, skippedRubyBoundary: false, touchesRuby: false };
  }
  if (!isSafeSceneReplace(view.state.doc.toString(), match, replacement)) {
    return { replaced: false, skippedRubyBoundary: true, touchesRuby: !!match.touchesRuby };
  }
  view.dispatch({
    changes: { from: match.from, to: match.to, insert: replacement },
    selection: EditorSelection.cursor(match.from + replacement.length),
    effects: EditorView.scrollIntoView(match.from, { y: 'center' }),
  });
  return { replaced: true, skippedRubyBoundary: false, touchesRuby: !!match.touchesRuby };
}

export function applyReplaceAll(view: EditorView, opts: SceneFindOptions, replacement: string): number {
  return applyReplaceAllDetailed(view, opts, replacement).replaced;
}

export function applyReplaceAllDetailed(view: EditorView, opts: SceneFindOptions, replacement: string): SceneReplaceAllResult {
  const fresh = computeSceneMatches(view.state, opts);
  if (!fresh.length) return { replaced: 0, skippedRubyBoundary: 0, touchesRuby: false };
  const docText = view.state.doc.toString();
  const proj = docText.includes('{') && docText.includes('|') ? projectBaseOnly(docText) : null;
  const safe: SceneMatch[] = [];
  const bySpan = new Map<number, SceneMatch[]>();
  let skippedRubyBoundary = 0;
  let touchedRuby = false;
  for (const m of fresh) {
    if (m.inReading || m.crossesRubyBoundary) {
      skippedRubyBoundary++;
      continue;
    }
    if (!m.touchesRuby || !proj) {
      safe.push(m);
      continue;
    }
    const spIdx = proj.spans.findIndex((s) => m.from >= s.baseFrom && m.to <= s.baseTo);
    if (spIdx < 0) {
      skippedRubyBoundary++;
      continue;
    }
    const list = bySpan.get(spIdx) ?? [];
    list.push(m);
    bySpan.set(spIdx, list);
  }
  if (proj) {
    for (const [spIdx, group] of bySpan) {
      const sp = proj.spans[spIdx];
      let combined = '';
      let cur = sp.baseFrom;
      for (const m of group) {
        combined += docText.slice(cur, m.from) + replacement;
        cur = m.to;
      }
      combined += docText.slice(cur, sp.baseTo);
      if (isValidFuriganaPart(combined, MAX_BASE_CHARS) && !/^(?:--|\+\+|~~|==|>>)/.test(combined)) {
        safe.push(...group);
        touchedRuby = true;
      } else {
        skippedRubyBoundary += group.length;
      }
    }
  }
  safe.sort((a, b) => a.from - b.from || a.to - b.to);
  if (!safe.length) return { replaced: 0, skippedRubyBoundary, touchesRuby: false };
  view.dispatch({ changes: replaceAllChanges(safe, replacement) });
  return { replaced: safe.length, skippedRubyBoundary, touchesRuby: touchedRuby };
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
