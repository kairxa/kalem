<script lang="ts">
  import { getContext, onDestroy, tick, untrack } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { autosize } from '../../actions/autosize';
  import { cleanCommentText, commentById, removeIfEmpty, resolveComment, setCommentText } from '../../editor/comments';
  import { editorView } from '../../editor/codemirror';
  import { dialectOf, type CommentInfo } from '../../editor/dialect/state';
  import { noteTag } from '../../editor/extensions';
  import { t } from '../../i18n';
  import { notes } from '../../stores/notes.svelte';
  import Glyph from '../format/Glyph.svelte';
  import { NOTES_LAYER, type NotesLayer } from '../margin/context';
  import MarginNote from '../margin/MarginNote.svelte';
  import { NoteEditing } from './editing';
  import { anchorsOf, focusWhenShown, pasteOneLine } from './util';

  let { comment }: { comment: CommentInfo } = $props();

  const layer = getContext<NotesLayer | undefined>(NOTES_LAYER);

  let area = $state<HTMLTextAreaElement>();
  let focused = $state(false);
  let draft = $state('');

  const tag = $derived(noteTag(comment.text));
  const def = $derived(tag?.def);
  const text = $derived(def ? tag!.rest : comment.text);
  const label = $derived(def ? def.label() : t('note.comment'));

  const live = (view: EditorView): CommentInfo | null => {
    const at = editing.bound;
    if (at === null) return editing.active ? null : commentById(view.state, comment.id);
    return dialectOf(view.state, 50).commentAt.get(at) ?? null;
  };

  const editing: NoteEditing = new NoteEditing(editorView, () => ({
    id: comment.id,
    quiet: true,
    relayout: () => layer?.schedule(true),
    userEvent: 'input.comment',
    text: (view: EditorView) => live(view)?.text ?? null,
    write: (view, text, session) => {
      const c = live(view);
      if (c) setCommentText(view, c.id, text, session);
    },
    remove: (view) => {
      const c = live(view) ?? commentById(view.state, comment.id);
      if (c) removeIfEmpty(view, c.id);
    },
    caretAfter: (view) => live(view)?.to ?? null,
    at: (view) => commentById(view.state, comment.id)?.comment.from ?? null,
    idAt: (view, pos) => dialectOf(view.state, 50).commentAt.get(pos)?.id ?? null,
    resync: (text) => (draft = text),
  }));

  $effect(() => () => editing.settle());

  let fresh = false;
  $effect(() => {
    const want = notes.focus;
    if (!want || want.id !== comment.id || !area) return;
    untrack(() => {
      notes.focus = null;
      fresh = want.fresh;
      const el = area!;
      void tick().then(() => focusWhenShown(el));
    });
  });

  onDestroy(() => {
    if (notes.writing === comment.id) notes.writing = null;
  });

  function onfocus(): void {
    focused = true;
    notes.writing = comment.id;
    draft = text;
    editing.begin(fresh);
    fresh = false;
  }

  function onblur(e: FocusEvent): void {
    focused = false;
    if (notes.writing === comment.id) notes.writing = null;
    editing.end(e.relatedTarget);
    if (!e.relatedTarget && area && !area.checkVisibility()) editorView()?.focus();
  }

  function resolve(): void {
    const view = editorView();
    if (!view) return;
    editing.settle();
    resolveComment(view, comment.id);
    view.focus();
  }
</script>

<MarginNote
  id={comment.id}
  kind="comment"
  ink="shu"
  anchor={{ type: 'pos', pos: comment.anchor }}
  order={comment.anchor}
  anchorEls={() => anchorsOf(comment.id)}
  testid="comment-note"
  role="group"
  aria-label={label}
  data-tag={tag?.tag}
  data-from={comment.highlight ? comment.highlight.from : comment.comment.from}
  data-to={comment.highlight ? comment.highlight.to : comment.comment.from}
  data-point={comment.highlight ? 'false' : 'true'}
>
  <div class="nh">
    <span>{label}</span>
    <button
      type="button"
      class="act"
      data-testid="comment-resolve"
      aria-label={t('note.resolveAria')}
      title={t('note.resolve')}
      onmousedown={(e) => e.preventDefault()}
      onclick={resolve}
    >
      <Glyph name="check" size={13} />
    </button>
  </div>
  <textarea
    bind:this={area}
    rows="1"
    data-testid="comment-text"
    aria-label={t('note.commentText')}
    placeholder={t('note.commentPlaceholder')}
    spellcheck="true"
    readonly={!!def}
    value={focused ? draft : text}
    use:autosize={focused ? draft : text}
    {onfocus}
    {onblur}
    onpaste={pasteOneLine}
    oninput={(e) => {
      const el = e.currentTarget;
      draft = el.value;
      editing.input(draft);
      const clean = cleanCommentText(draft);
      if (clean !== draft) {
        const caret = (el.selectionStart ?? draft.length) + clean.length - draft.length;
        draft = clean;
        void tick().then(() => el.setSelectionRange(caret, caret));
      }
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
    color: var(--ink);
    caret-color: var(--shu);
  }
  textarea::placeholder {
    color: var(--ink-3);
  }
  textarea:focus {
    outline: none;
    box-shadow: 0 1px 0 color-mix(in oklch, var(--shu) 55%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    .act {
      transition: none;
    }
  }
</style>
