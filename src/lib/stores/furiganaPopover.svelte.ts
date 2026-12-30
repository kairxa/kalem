import { syntaxTree } from '@codemirror/language';
import type { EditorView } from '@codemirror/view';
import { isValidFuriganaPart, MAX_BASE_CHARS } from '../editor/dialect/furigana';
import { registerFuriganaOpenHandler } from '../editor/extensions/rubyWrap';
import { formatHooks } from '../editor/formatKeys';
import { t } from '../i18n';
import { ui } from './ui.svelte';
import { deskDock } from './deskDock.svelte';
import { project } from './project.svelte';

export interface FuriganaEditTarget {
  view: EditorView;
  from: number;
  to: number;
  base: string;
  reading: string;
  editing: boolean;
  focusField: 'base' | 'reading';
}

class FuriganaPopoverStore {
  target = $state<FuriganaEditTarget | null>(null);

  constructor() {
    deskDock.registerDeskModal(
      'furigana',
      () => this.target !== null,
      () => {
        if (!this.target) return false;
        this.close(true);
        return true;
      },
    );
    registerFuriganaOpenHandler((view, from, to) => {
      this.openForSpan(view, from, to);
    });
    formatHooks.furigana = (view) => this.openFromView(view);
    const cleanup = () => this.close(false);
    if (typeof project?.onSession === 'function') project.onSession(cleanup);
    else queueMicrotask(() => project?.onSession?.(cleanup));
  }

  openForSpan(view: EditorView, from: number, to: number): boolean {
    if (view.state.readOnly) return false;
    const raw = view.state.doc.sliceString(from, to);
    const pipe = raw.indexOf('|');
    if (!raw.startsWith('{') || !raw.endsWith('}') || pipe <= 1) return false;
    const base = raw.slice(1, pipe);
    const reading = raw.slice(pipe + 1, -1);
    this.target = { view, from, to, base, reading, editing: true, focusField: 'reading' };
    return true;
  }

  openFromView(view: EditorView): boolean {
    if (view.state.readOnly) return false;
    const sel = view.state.selection.main;
    const tree = syntaxTree(view.state);
    for (const side of [-1, 1] as const) {
      for (let n: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(sel.from, side); n; n = n.parent) {
        if (n.name === 'Furigana' && sel.to <= n.to) {
          return this.openForSpan(view, n.from, n.to);
        }
      }
    }
    if (!sel.empty) {
      let overlapsRuby = false;
      tree.iterate({
        from: sel.from,
        to: sel.to,
        enter(ref) {
          if (ref.name === 'Furigana') {
            overlapsRuby = true;
            return false;
          }
        },
      });
      const selected = view.state.doc.sliceString(sel.from, sel.to);
      if (!overlapsRuby && isValidFuriganaPart(selected, MAX_BASE_CHARS) && !/[*_~`[\]]/.test(selected)) {
        this.target = {
          view,
          from: sel.from,
          to: sel.to,
          base: selected,
          reading: '',
          editing: false,
          focusField: 'reading',
        };
        return true;
      }
      ui.toast(t('furigana.invalidSelection'), 'info', { key: 'furigana-select' });
      return false;
    }
    this.target = {
      view,
      from: sel.from,
      to: sel.to,
      base: '',
      reading: '',
      editing: false,
      focusField: 'base',
    };
    return true;
  }

  close(refocus = true): void {
    const view = this.target?.view;
    this.target = null;
    if (refocus && view) view.focus();
  }
}

export const furiganaPopover = new FuriganaPopoverStore();
