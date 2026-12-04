import { Prec, StateEffect, type Extension } from '@codemirror/state';
import {
  EditorView,
  ViewPlugin,
  keymap,
  type Command,
  type DecorationSet,
  type KeyBinding,
  type ViewUpdate,
} from '@codemirror/view';

export const imeRebuild = StateEffect.define<null>();

export function isComposing(view: EditorView): boolean {
  return view.composing || view.compositionStarted;
}

export function isImeKey(event: KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === 229;
}

export interface ImeDecorationOptions {
  needsRebuild?: (update: ViewUpdate) => boolean;
  patch?: (update: ViewUpdate, mapped: DecorationSet) => DecorationSet;
}

export function imeSafeDecorations(build: (view: EditorView) => DecorationSet, opts: ImeDecorationOptions = {}) {
  const needsRebuild = opts.needsRebuild ?? ((u: ViewUpdate) => u.docChanged || u.viewportChanged);
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      pending = false;

      constructor(view: EditorView) {
        this.decorations = build(view);
      }

      update(u: ViewUpdate) {
        if (isComposing(u.view)) {
          if (u.docChanged) this.decorations = this.decorations.map(u.changes);
          this.pending = true;
          return;
        }
        const forced = u.transactions.some((tr) => tr.effects.some((e) => e.is(imeRebuild)));
        if (this.pending || forced || needsRebuild(u)) {
          this.pending = false;
          this.decorations = build(u.view);
        } else if (u.docChanged) {
          const mapped = this.decorations.map(u.changes);
          this.decorations = opts.patch ? opts.patch(u, mapped) : mapped;
        }
      }
    },
    { decorations: (p) => p.decorations },
  );
}

export const rebuildAfterComposition: Extension = EditorView.domEventHandlers({
  compositionend(_event, view) {
    requestAnimationFrame(() => {
      if (view.dom.isConnected && !isComposing(view)) view.dispatch({ effects: imeRebuild.of(null) });
    });
    return false;
  },
});

const imeKeydown = new WeakMap<EditorView, boolean>();

const trackImeKeydown: Extension = Prec.highest(
  EditorView.domEventHandlers({
    keydown(event, view) {
      imeKeydown.set(view, isImeKey(event));
      return false;
    },
  }),
);

export function imeSafe(run: Command): Command {
  return (view) => !(isComposing(view) || imeKeydown.get(view)) && run(view);
}

export function imeSafeKeymap(bindings: readonly KeyBinding[]): Extension {
  return [
    trackImeKeydown,
    keymap.of(
      bindings.map((b) => ({
        ...b,
        run: b.run && imeSafe(b.run),
        shift: b.shift && imeSafe(b.shift),
      })),
    ),
  ];
}
