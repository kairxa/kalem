import { Prec, StateEffect, StateField, Transaction, type Extension, type Range, type Text } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { isComposing } from '../ime';

export type VeilScope = 'line' | 'paragraph' | 'full';

interface VisualLineSpan {
  from: number;
  to: number;
}

interface MeasuredSpan extends VisualLineSpan {
  docAtRead: Text;
  headAtRead: number;
  assocAtRead: number;
}

export const NO_VEIL: Extension = [];

const setVeilVisualLine = StateEffect.define<VisualLineSpan | null>();

const BLUR_LINE = Decoration.line({ class: 'cm-veil-blur' });
const BLUR_MARK = Decoration.mark({ class: 'cm-veil-blur' });
const veilMeasureKey = {};

const veilVisualLineField = StateField.define<VisualLineSpan | null>({
  create: () => null,
  update(value, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setVeilVisualLine)) return effect.value;
    }
    let next = value;
    if (next && tr.docChanged) {
      const from = tr.changes.mapPos(next.from, -1);
      const to = tr.changes.mapPos(next.to, 1);
      next = from <= to ? { from, to } : null;
    }
    if (next && tr.selection) {
      const head = tr.state.selection.main.head;
      if (head < next.from || head > next.to) return null;
    }
    return next;
  },
});

function buildLineVeilDecorations(view: EditorView): DecorationSet {
  const { doc, selection } = view.state;
  const head = selection.main.head;
  const activeLine = doc.lineAt(head);
  const measured = view.state.field(veilVisualLineField, false) ?? null;
  const validSpan =
    measured &&
    measured.from >= activeLine.from &&
    measured.to <= activeLine.to &&
    measured.from <= measured.to &&
    head >= measured.from &&
    head <= measured.to
      ? measured
      : null;

  const out: Range<Decoration>[] = [];
  let prev = 0;
  for (const { from, to } of view.visibleRanges) {
    const startNum = Math.max(doc.lineAt(from).number, prev + 1);
    const endNum = doc.lineAt(to).number;
    for (let n = startNum; n <= endNum; n++) {
      prev = n;
      const line = doc.line(n);
      if (n !== activeLine.number) {
        out.push(BLUR_LINE.range(line.from));
        continue;
      }
      if (!validSpan) continue;
      if (line.from < validSpan.from) out.push(BLUR_MARK.range(line.from, validSpan.from));
      if (validSpan.to < line.to) out.push(BLUR_MARK.range(validSpan.to, line.to));
    }
  }
  return Decoration.set(out, true);
}

function scheduleVisualLineMeasure(view: EditorView): void {
  view.requestMeasure<MeasuredSpan | null>({
    key: veilMeasureKey,
    read(v) {
      if (!v.dom.isConnected || isComposing(v)) return null;
      const sel = v.state.selection.main;
      const line = v.state.doc.lineAt(sel.head);
      const startPos = v.moveToLineBoundary(sel, false).head;
      const endPos = v.moveToLineBoundary(sel, true).head;
      const from = Math.max(line.from, Math.min(startPos, endPos, line.to));
      const to = Math.min(line.to, Math.max(startPos, endPos, line.from));
      return { from, to, docAtRead: v.state.doc, headAtRead: sel.head, assocAtRead: sel.assoc };
    },
    write(measured, v) {
      if (!measured) return;
      const cur = v.state.field(veilVisualLineField, false) ?? null;
      if (cur && cur.from === measured.from && cur.to === measured.to) return;
      const payload: VisualLineSpan = { from: measured.from, to: measured.to };
      const { docAtRead, headAtRead, assocAtRead } = measured;
      queueMicrotask(() => {
        if (!v.dom.isConnected || v.state.doc !== docAtRead || isComposing(v)) return;
        const sel = v.state.selection.main;
        if (sel.head !== headAtRead || sel.assoc !== assocAtRead) return;
        const latest = v.state.field(veilVisualLineField, false) ?? null;
        if (latest && latest.from === payload.from && latest.to === payload.to) return;
        v.dispatch({
          effects: setVeilVisualLine.of(payload),
          annotations: Transaction.addToHistory.of(false),
        });
      });
    },
  });
}

const lineVeilPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    #pendingRebuild = false;
    constructor(view: EditorView) {
      this.decorations = buildLineVeilDecorations(view);
      scheduleVisualLineMeasure(view);
    }
    update(u: ViewUpdate): void {
      if (isComposing(u.view)) {
        if (u.docChanged) {
          this.decorations = this.decorations.map(u.changes);
          this.#pendingRebuild = true;
        } else if (u.selectionSet || u.viewportChanged || u.geometryChanged) {
          this.#pendingRebuild = true;
        }
        return;
      }
      const hasEffect = u.transactions.some((tr) => tr.effects.some((e) => e.is(setVeilVisualLine)));
      if (this.#pendingRebuild || u.docChanged || u.selectionSet || u.viewportChanged || u.geometryChanged || hasEffect) {
        this.#pendingRebuild = false;
        this.decorations = buildLineVeilDecorations(u.view);
      }
      if (!hasEffect && (u.docChanged || u.selectionSet || u.viewportChanged || u.geometryChanged)) {
        scheduleVisualLineMeasure(u.view);
      }
    }
    rebuildAfterCompose(view: EditorView): void {
      this.#pendingRebuild = false;
      this.decorations = buildLineVeilDecorations(view);
      scheduleVisualLineMeasure(view);
    }
  },
  {
    decorations: (v) => v.decorations,
    eventHandlers: {
      compositionend(_e, view) {
        const plugin = view.plugin(lineVeilPlugin);
        if (plugin) plugin.rebuildAfterCompose(view);
        else scheduleVisualLineMeasure(view);
      },
    },
  },
);

const lineVeilExtension: Extension = [veilVisualLineField, lineVeilPlugin];

const fullVeilExtension: Extension = Prec.high(
  EditorView.contentAttributes.of({
    spellcheck: 'false',
    autocorrect: 'off',
    autocapitalize: 'off',
    writingsuggestions: 'false',
  }),
);

export function veilExtensionFor(scope: VeilScope | null): Extension {
  if (scope === 'line') return lineVeilExtension;
  if (scope === 'full') return fullVeilExtension;
  return NO_VEIL;
}
