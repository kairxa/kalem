import type { EditorView, KeyBinding } from '@codemirror/view';
import { toggleBold, toggleHeading, toggleItalic, toggleQuote, toggleStrike } from './format';
import { runComment, runFootnote } from '../components/notes/run';

export const formatHooks: {
  link: (view: EditorView) => boolean;
  menu: (view: EditorView) => boolean;
  thesaurus: (view: EditorView) => boolean;
  grammar: (view: EditorView) => boolean;
  isLiveProse: () => boolean;
  saveCutting: (mode: 'move' | 'copy') => boolean;
  splitScene: () => boolean;
  readAloudFromHere: () => boolean;
  furigana: (view: EditorView) => boolean;
} = {
  link: () => false,
  menu: () => false,
  thesaurus: () => false,
  grammar: () => false,
  isLiveProse: () => true,
  saveCutting: () => false,
  splitScene: () => false,
  readAloudFromHere: () => false,
  furigana: () => false,
};

export const formatKeymap: readonly KeyBinding[] = [
  { key: 'Mod-b', run: toggleBold },
  { key: 'Mod-i', run: toggleItalic },
  { key: 'Mod-Shift-x', run: toggleStrike },
  { key: 'Mod-k', run: (view) => formatHooks.link(view) },
  { key: 'Mod-Alt-1', run: toggleHeading(1) },
  { key: 'Mod-Alt-2', run: toggleHeading(2) },
  { key: 'Mod-Alt-3', run: toggleHeading(3) },
  { key: 'Mod->', run: toggleQuote },
  { key: 'Mod-Shift-.', run: toggleQuote },
  { key: 'Mod-Alt-m', run: runComment },
  { key: 'Mod-Alt-f', run: runFootnote },
  { key: 'Mod-Alt-r', run: (view) => !view.composing && formatHooks.isLiveProse() && formatHooks.furigana(view) },
  { key: 'Shift-F7', run: (view) => formatHooks.thesaurus(view) },
  { key: 'Alt-Enter', run: (view) => formatHooks.grammar(view) },
  { key: 'Shift-F10', run: (view) => formatHooks.menu(view) },
  { key: 'ContextMenu', run: (view) => formatHooks.menu(view) },
];
