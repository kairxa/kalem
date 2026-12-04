import { RangeSetBuilder, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type DecorationSet } from '@codemirror/view';
import { cleanCommentText, resolveComment, setCommentText } from '../editor/comments';
import { dialectOf, type CommentInfo } from '../editor/dialect/state';
import { deleteFootnote, setFootnoteText } from '../editor/footnotes';
import { t } from '../i18n';

interface InlineSlipSpec {
  id: string;
  kind: 'comment' | 'footnote';
  label: string;
  text: string;
  quote: string;
  quoteLead?: string;
  footnoteLabel?: string;
  footnoteNumber?: number;
  open: boolean;
}

const toggleSlipEffect = StateEffect.define<string>();

export function toggleInlineSlip(view: EditorView, id: string): void {
  view.dispatch({ effects: toggleSlipEffect.of(id) });
}

const setHotCodexEffect = StateEffect.define<{ from: number; to: number } | null>();

export function setHotCodexRange(view: EditorView, range: { from: number; to: number } | null): void {
  view.dispatch({ effects: setHotCodexEffect.of(range) });
}

const HOT_CODEX_MARK = Decoration.mark({ class: 'cm-codex-mention is-hot' });

const hotCodexField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    let next = tr.docChanged ? value.map(tr.changes) : value;
    for (const effect of tr.effects) {
      if (effect.is(setHotCodexEffect)) {
        const range = effect.value;
        if (!range) {
          next = Decoration.none;
        } else {
          const from = Math.max(0, Math.min(range.from, tr.state.doc.length));
          const to = Math.max(from, Math.min(range.to, tr.state.doc.length));
          next = to > from ? Decoration.set([HOT_CODEX_MARK.range(from, to)]) : Decoration.none;
        }
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

export function mobileCodexHighlightExtension(): Extension {
  return hotCodexField;
}

function seedSlipStates(state: EditorState, prev?: ReadonlyMap<string, boolean>): Map<string, boolean> {
  const next = new Map<string, boolean>();
  const index = dialectOf(state);
  for (const c of index.comments) {
    const existing = prev?.get(c.id);
    next.set(c.id, existing !== undefined ? existing : c.text.length <= 160);
  }
  for (const f of index.footnotes) {
    const existing = prev?.get(f.id);
    next.set(f.id, existing !== undefined ? existing : f.text.length <= 160);
  }
  return next;
}

const openSlipsField = StateField.define<Map<string, boolean>>({
  create: (state) => seedSlipStates(state),
  update(value, tr) {
    let next = tr.docChanged ? seedSlipStates(tr.state, value) : value;
    for (const effect of tr.effects) {
      if (effect.is(toggleSlipEffect)) {
        if (next === value) next = new Map(value);
        const cur = next.get(effect.value) ?? false;
        next.set(effect.value, !cur);
      }
    }
    return next;
  },
});

function makeChevronSvg(): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 12 12');
  svg.setAttribute('width', '12');
  svg.setAttribute('height', '12');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('class', 'cm-inline-slip-chev');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', 'M4.2 2.5 L7.8 6 L4.2 9.5');
  path.setAttribute('fill', 'none');
  path.setAttribute('stroke', 'currentColor');
  path.setAttribute('stroke-width', '1.4');
  path.setAttribute('stroke-linecap', 'round');
  path.setAttribute('stroke-linejoin', 'round');
  svg.append(path);
  return svg;
}

function autosizeArea(area: HTMLTextAreaElement): void {
  area.style.height = 'auto';
  const lh = parseFloat(getComputedStyle(area).lineHeight) || 22;
  const maxH = Math.round(lh * 4 + 12);
  const next = Math.min(maxH, Math.max(Math.round(lh + 8), area.scrollHeight));
  area.style.height = `${next}px`;
  area.style.overflowY = area.scrollHeight > maxH ? 'auto' : 'hidden';
}

function renderQuote(el: HTMLElement, spec: InlineSlipSpec): void {
  el.textContent = '';
  if (spec.kind === 'footnote' && spec.quoteLead) {
    el.append(document.createTextNode(spec.quoteLead));
  }
  const mark = document.createElement('mark');
  mark.textContent = spec.quote;
  if (spec.kind === 'footnote' && spec.footnoteNumber !== undefined) {
    const sup = document.createElement('sup');
    sup.textContent = String(spec.footnoteNumber);
    mark.append(sup);
  }
  el.append(mark);
}

class InlineNoteWidget extends WidgetType {
  constructor(readonly spec: InlineSlipSpec) {
    super();
  }

  eq(other: InlineNoteWidget): boolean {
    const a = this.spec;
    const b = other.spec;
    return (
      a.id === b.id &&
      a.kind === b.kind &&
      a.label === b.label &&
      a.text === b.text &&
      a.quote === b.quote &&
      a.quoteLead === b.quoteLead &&
      a.footnoteNumber === b.footnoteNumber &&
      a.open === b.open
    );
  }

  updateDOM(dom: HTMLElement): boolean {
    if (dom.dataset.noteId !== this.spec.id) return false;
    const isOpenNow = dom.classList.contains('is-open');
    if (isOpenNow !== this.spec.open) {
      const area = dom.querySelector<HTMLTextAreaElement>('.cm-inline-slip-input');
      if (isOpenNow && area && document.activeElement === area) {
        return true;
      }
      return false;
    }
    const kindSpan = dom.querySelector<HTMLElement>('.cm-inline-slip-kind');
    if (kindSpan) kindSpan.textContent = this.spec.label;
    const placeholder =
      this.spec.kind === 'comment' ? t('note.commentPlaceholder') : t('note.footnotePlaceholder');
    if (!this.spec.open) {
      const preview = dom.querySelector<HTMLElement>('.cm-inline-slip-preview');
      if (preview) preview.textContent = this.spec.text || placeholder;
      return true;
    }
    const quote = dom.querySelector<HTMLElement>('.cm-inline-slip-quote');
    if (quote) renderQuote(quote, this.spec);
    const area = dom.querySelector<HTMLTextAreaElement>('.cm-inline-slip-input');
    if (area) {
      if (document.activeElement !== area && area.value !== this.spec.text) {
        area.value = this.spec.text;
      }
      autosizeArea(area);
    }
    return true;
  }

  toDOM(view: EditorView): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = `cm-inline-slip ${this.spec.kind}${this.spec.open ? ' is-open' : ''}`;
    wrap.dataset.testid = 'inline-note-slip';
    wrap.dataset.noteKind = this.spec.kind;
    wrap.dataset.noteId = this.spec.id;
    wrap.contentEditable = 'false';

    const placeholder =
      this.spec.kind === 'comment' ? t('note.commentPlaceholder') : t('note.footnotePlaceholder');

    const head = document.createElement('div');
    head.className = 'cm-inline-slip-head';

    const toggle = document.createElement('button');
    toggle.type = 'button';
    toggle.className = 'cm-inline-slip-toggle';
    toggle.dataset.testid = 'inline-note-toggle';
    toggle.setAttribute('aria-expanded', String(this.spec.open));
    toggle.append(makeChevronSvg());
    const kindSpan = document.createElement('span');
    kindSpan.className = 'cm-inline-slip-kind';
    kindSpan.textContent = this.spec.label;
    toggle.append(kindSpan);

    if (!this.spec.open) {
      const preview = document.createElement('span');
      preview.className = 'cm-inline-slip-preview';
      preview.textContent = this.spec.text || placeholder;
      toggle.append(preview);
    }

    toggle.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (document.activeElement instanceof HTMLElement && wrap.contains(document.activeElement)) {
        document.activeElement.blur();
      }
      toggleInlineSlip(view, this.spec.id);
    });
    head.append(toggle);

    if (this.spec.open) {
      const act = document.createElement('button');
      act.type = 'button';
      act.className = 'cm-inline-slip-act';
      act.dataset.testid = this.spec.kind === 'comment' ? 'inline-note-resolve' : 'inline-note-delete';
      act.textContent =
        this.spec.kind === 'comment'
          ? t('note.resolve')
          : t('note.footnoteDelete', { n: this.spec.footnoteNumber ?? 1 });
      act.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        if (this.spec.kind === 'comment') {
          resolveComment(view, this.spec.id);
        } else if (this.spec.footnoteLabel) {
          deleteFootnote(view, this.spec.footnoteLabel);
        }
      });
      head.append(act);
    }

    wrap.append(head);

    if (this.spec.open) {
      if (this.spec.quote) {
        const quote = document.createElement('p');
        quote.className = 'cm-inline-slip-quote';
        renderQuote(quote, this.spec);
        wrap.append(quote);
      }
      const area = document.createElement('textarea');
      area.className = 'cm-inline-slip-input';
      area.dataset.testid = 'inline-note-input';
      area.rows = 1;
      area.value = this.spec.text;
      area.placeholder = placeholder;
      area.setAttribute('aria-label', this.spec.label);
      const commit = () => {
        autosizeArea(area);
        if (this.spec.kind === 'comment') {
          setCommentText(view, this.spec.id, cleanCommentText(area.value));
        } else if (this.spec.footnoteLabel) {
          setFootnoteText(view, this.spec.footnoteLabel, area.value);
        }
      };
      area.addEventListener('mousedown', (e) => e.stopPropagation());
      area.addEventListener('pointerdown', (e) => e.stopPropagation());
      area.addEventListener('keydown', (e) => e.stopPropagation());
      area.addEventListener('input', commit);
      area.addEventListener('change', commit);
      wrap.append(area);
      requestAnimationFrame(() => autosizeArea(area));
    }

    return wrap;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

function quoteForComment(state: EditorState, c: CommentInfo): string {
  if (!c.highlight) return '';
  return state.sliceDoc(c.highlight.innerFrom, c.highlight.innerTo).trim().slice(0, 140);
}

export function splitFootnoteAnchor(state: EditorState, refFrom: number): { lead: string; word: string } {
  const line = state.doc.lineAt(Math.min(refFrom, state.doc.length));
  let start = Math.max(line.from, refFrom - 36);
  const clipped = start > line.from;
  if (clipped) {
    const raw = state.sliceDoc(start, refFrom);
    const spaceAt = raw.search(/\s/);
    if (spaceAt >= 0 && spaceAt < raw.length - 1) start += spaceAt + 1;
  }
  const full = state.sliceDoc(start, refFrom).trimEnd();
  if (!full) return { lead: '', word: '' };
  const lastSpace = full.search(/\s+\S+$/);
  if (lastSpace < 0) {
    return { lead: clipped ? '…' : '', word: full };
  }
  const leadText = full.slice(0, lastSpace + 1);
  const word = full.slice(lastSpace).trim();
  return { lead: `${clipped ? '…' : ''}${leadText}`, word };
}

function buildInlineDecorations(state: EditorState): DecorationSet {
  const openMap = state.field(openSlipsField, false);
  const index = dialectOf(state);
  const entries: { pos: number; spec: InlineSlipSpec }[] = [];

  for (const c of index.comments) {
    if (c.anchor > state.doc.length) continue;
    const line = state.doc.lineAt(c.anchor);
    entries.push({
      pos: line.to,
      spec: {
        id: c.id,
        kind: 'comment',
        label: t('note.comment'),
        text: c.text,
        quote: quoteForComment(state, c),
        open: openMap?.get(c.id) ?? c.text.length <= 160,
      },
    });
  }

  for (const f of index.footnotes) {
    const ref = f.refs[0];
    if (!ref || ref.from > state.doc.length) continue;
    const line = state.doc.lineAt(ref.from);
    const anchor = splitFootnoteAnchor(state, ref.from);
    entries.push({
      pos: line.to,
      spec: {
        id: f.id,
        kind: 'footnote',
        label: `${t('note.footnote')} ${f.number}`,
        text: f.text,
        quote: anchor.word,
        quoteLead: anchor.lead,
        footnoteLabel: f.label,
        footnoteNumber: f.number,
        open: openMap?.get(f.id) ?? f.text.length <= 160,
      },
    });
  }

  entries.sort((a, b) => a.pos - b.pos);
  const builder = new RangeSetBuilder<Decoration>();
  for (const entry of entries) {
    builder.add(
      entry.pos,
      entry.pos,
      Decoration.widget({
        widget: new InlineNoteWidget(entry.spec),
        block: true,
        side: 1,
      }),
    );
  }
  return builder.finish();
}

const inlineNotesField = StateField.define<DecorationSet>({
  create: (state) => buildInlineDecorations(state),
  update(value, tr) {
    if (tr.docChanged || tr.effects.some((e) => e.is(toggleSlipEffect))) {
      return buildInlineDecorations(tr.state);
    }
    return value;
  },
  provide: (field) => EditorView.decorations.from(field),
});

export function inlineNotesExtension(): Extension {
  return [openSlipsField, inlineNotesField];
}
