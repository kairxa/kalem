<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { autosize } from '../../actions/autosize';
  import { editorView } from '../../editor/codemirror';
  import { dialectOf, type FootnoteInfo } from '../../editor/dialect/state';
  import { definitionOf, deleteFootnote, setFootnoteText } from '../../editor/footnotes';
  import { t } from '../../i18n';
  import { notes } from '../../stores/notes.svelte';
  import Glyph from '../format/Glyph.svelte';
  import MarginNote from '../margin/MarginNote.svelte';
  import { NoteEditing } from './editing';
  import { anchorsOf, focusWhenShown } from './util';

  let { footnote }: { footnote: FootnoteInfo } = $props();

  let area = $state<HTMLTextAreaElement>();
  let focused = $state(false);
  let draft = $state('');

  const textOf = (view: EditorView): string | null => {
    const def = definitionOf(view.state, footnote.label);
    return def ? view.state.doc.sliceString(def.textFrom, def.textTo) : null;
  };

  const editing = new NoteEditing(editorView, () => ({
    id: footnote.id,
    userEvent: 'input.footnote',
    text: textOf,
    write: (view, text, session) => void setFootnoteText(view, footnote.label, text, session),
    remove: (view) => void deleteFootnote(view, footnote.label),
    caretAfter: (view) => dialectOf(view.state, 50).refs.find((r) => r.label === footnote.label)?.to ?? null,
    resync: (text) => (draft = text),
  }));

  $effect(() => () => editing.settle());

  let fresh = false;
  $effect(() => {
    const want = notes.focus;
    if (!want || want.id !== footnote.id || !area) return;
    untrack(() => {
      notes.focus = null;
      fresh = want.fresh;
      const el = area!;
      void tick().then(() => focusWhenShown(el));
    });
  });

  onDestroy(() => {
    if (notes.writing === footnote.id) notes.writing = null;
  });

  function onfocus(): void {
    focused = true;
    notes.writing = footnote.id;
    draft = footnote.text;
    editing.begin(fresh);
    fresh = false;
  }

  function onblur(e: FocusEvent): void {
    focused = false;
    if (notes.writing === footnote.id) notes.writing = null;
    editing.end(e.relatedTarget);
    if (!e.relatedTarget && area && !area.checkVisibility()) editorView()?.focus();
  }

  function onpaste(e: ClipboardEvent & { currentTarget: HTMLTextAreaElement }): void {
    const text = e.clipboardData?.getData('text/plain');
    if (!text || !/[\r\n]/.test(text)) return;
    e.preventDefault();
    const el = e.currentTarget;
    el.setRangeText(text.replace(/[ \t]*[\r\n]+[ \t]*/g, ' '), el.selectionStart, el.selectionEnd, 'end');
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }

  function remove(): void {
    const view = editorView();
    if (!view) return;
    editing.settle();
    deleteFootnote(view, footnote.label);
    view.focus();
  }

  function linePos(ref: number): number {
    const view = editorView();
    if (!view || ref <= 0 || ref > view.state.doc.length) return ref;
    return view.state.doc.lineAt(ref).from < ref ? ref - 1 : ref;
  }
</script>

<MarginNote
  id={footnote.id}
  kind="footnote"
  ink="akari"
  anchor={{ type: 'pos', pos: linePos(footnote.refs[0].from) }}
  order={footnote.refs[0].from}
  anchorEls={() => anchorsOf(footnote.id)}
  testid="footnote-note"
  role="group"
  aria-label={t('editor.footnoteRef', { n: footnote.number })}
  data-from={footnote.refs[0].from}
  data-label={footnote.label}
  data-number={footnote.number}
>
  <div class="nh">
    <span>{t('note.footnote')}</span>
    <span class="num" data-testid="footnote-number">{footnote.number}</span>
    <button
      type="button"
      class="act"
      data-testid="footnote-delete"
      aria-label={t('note.footnoteDelete', { n: footnote.number })}
      title={t('note.footnoteDelete', { n: footnote.number })}
      onmousedown={(e) => e.preventDefault()}
      onclick={remove}
    >
      <Glyph name="cross" size={12} />
    </button>
  </div>
  <textarea
    bind:this={area}
    rows="1"
    data-testid="footnote-text"
    aria-label={t('note.footnoteText', { n: footnote.number })}
    placeholder={t('note.footnotePlaceholder')}
    readonly={footnote.continued}
    title={footnote.continued ? t('note.footnoteLong') : undefined}
    data-continued={footnote.continued ? 'true' : undefined}
    spellcheck="true"
    value={focused ? draft : footnote.text}
    use:autosize={focused ? draft : footnote.text}
    {onfocus}
    {onblur}
    {onpaste}
    oninput={(e) => {
      draft = e.currentTarget.value;
      editing.input(draft);
    }}
    onkeydown={(e) => editing.key(e)}
  ></textarea>
</MarginNote>

<style>
  .nh {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--c);
    margin-bottom: 3px;
  }
  .num {
    font-family: var(--serif);
    font-size: 14px;
    letter-spacing: 0;
    font-variant-numeric: lining-nums;
  }
  .act {
    margin-left: auto;
    width: 22px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition:
      opacity 0.2s,
      background-color 0.2s;
  }
  :global(.note:hover) .act,
  :global(.note:focus-within) .act,
  .act:focus-visible {
    opacity: 1;
  }
  .act:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .act:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  textarea {
    display: block;
    width: 100%;
    margin: 0;
    padding: 0;
    border: none;
    background: transparent;
    resize: none;
    overflow: hidden;
    font: inherit;
    color: var(--ink-2);
    caret-color: var(--akari);
    transition: color 0.2s;
  }
  :global(.note.hot) textarea,
  textarea:focus {
    color: var(--ink);
  }
  textarea::placeholder {
    color: var(--ink-3);
  }
  textarea:focus {
    outline: none;
    box-shadow: 0 1px 0 color-mix(in oklch, var(--akari) 55%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    .act,
    textarea {
      transition: none;
    }
  }
</style>
