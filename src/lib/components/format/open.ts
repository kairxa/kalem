import type { EditorView } from '@codemirror/view';
import { isComposing } from '../../editor/ime';
import { linkAt } from '../../editor/format';
import { editorSession } from '../../stores/editorSession.svelte';
import { packs } from '../../stores/packs.svelte';
import { ui } from '../../stores/ui.svelte';
import { wordAtPos } from '../../writing/word';

const usable = (view: EditorView) => !!editorSession.activeId && !view.state.readOnly && !isComposing(view);

export function openLinkPopover(view: EditorView): boolean {
  if (!usable(view)) return false;
  const { from, to } = view.state.selection.main;
  const start = view.coordsAtPos(from, 1) ?? view.coordsAtPos(from, -1);
  const end = view.coordsAtPos(to, -1) ?? start;
  const box = view.contentDOM.getBoundingClientRect();
  const link = linkAt(view.state, from, to);
  ui.editorMenu = null;
  ui.thesaurusPopover = null;
  ui.grammarPopover = null;
  ui.linkPopover = {
    left: start?.left ?? box.left,
    top: start?.top ?? box.top,
    bottom: Math.max(start?.bottom ?? box.top + 24, end?.bottom ?? 0),
    url: link?.url ?? '',
    existing: !!link,
  };
  return true;
}

export function openThesaurusPopover(view: EditorView, focus = true): boolean {
  if (!usable(view)) return false;
  const sel = view.state.selection.main;
  const line = view.state.doc.lineAt(sel.from);
  if (sel.to > line.to) return false;
  const hit = wordAtPos(line.text, sel.from - line.from, sel.to - line.from);
  if (!hit) return false;
  const target = { from: line.from + hit.from, to: line.from + hit.to, word: hit.word };
  const start = view.coordsAtPos(target.from, 1) ?? view.coordsAtPos(target.from, -1);
  const end = view.coordsAtPos(target.to, -1) ?? start;
  const box = view.contentDOM.getBoundingClientRect();
  ui.editorMenu = null;
  ui.linkPopover = null;
  ui.grammarPopover = null;
  ui.thesaurusPopover = {
    left: start?.left ?? box.left,
    right: Math.max(start?.right ?? box.left, end?.right ?? 0),
    top: start?.top ?? box.top,
    bottom: Math.max(start?.bottom ?? box.top + 24, end?.bottom ?? 0),
    from: target.from,
    to: target.to,
    word: target.word,
    focus,
  };
  return true;
}

export function openGrammarPopover(view: EditorView, pos?: number, focus = true): boolean {
  if (!usable(view)) return false;
  const at = pos ?? view.state.selection.main.head;
  const lint = packs.lintAt(view.state, at);
  if (!lint) return false;
  const start = view.coordsAtPos(lint.from, 1) ?? view.coordsAtPos(lint.from, -1);
  const end = view.coordsAtPos(lint.to, -1) ?? start;
  const box = view.contentDOM.getBoundingClientRect();
  ui.editorMenu = null;
  ui.linkPopover = null;
  ui.thesaurusPopover = null;
  ui.grammarPopover = {
    left: start?.left ?? box.left,
    right: Math.max(start?.right ?? box.left, end?.right ?? 0),
    top: start?.top ?? box.top,
    bottom: Math.max(start?.bottom ?? box.top + 24, end?.bottom ?? 0),
    lint,
    focus,
  };
  return true;
}

export function openEditorMenu(view: EditorView, at?: { x: number; y: number }): boolean {
  if (!editorSession.activeId || isComposing(view)) return false;
  let anchor: { x: number; y: number; above?: number } | undefined = at;
  if (!anchor) {
    const head = view.state.selection.main.head;
    const c = view.coordsAtPos(head, 1) ?? view.coordsAtPos(head, -1);
    const box = view.contentDOM.getBoundingClientRect();
    anchor = { x: c?.left ?? box.left, y: (c?.bottom ?? box.top) + 4, above: (c?.top ?? box.top) - 4 };
  }
  ui.linkPopover = null;
  ui.thesaurusPopover = null;
  ui.grammarPopover = null;
  ui.editorMenu = anchor;
  return true;
}
