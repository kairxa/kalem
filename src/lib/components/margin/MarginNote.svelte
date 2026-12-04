<script lang="ts">
  import { getContext, untrack, type Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { NOTES_LAYER, type NoteSpec, type NoteView, type NotesLayer } from './context';

  type Props = NoteSpec & { testid?: string; children?: Snippet } & Omit<HTMLAttributes<HTMLDivElement>, 'id' | 'children'>;

  let { id, kind, ink, anchor, order, pinned = false, anchorEls, testid, children, class: cls = '', ...rest }: Props = $props();

  const layer = getContext<NotesLayer | undefined>(NOTES_LAYER);
  const view: NoteView = $state({ top: 0, hidden: true, placed: false, hot: false, instant: true });
  let el = $state<HTMLDivElement>();

  $effect(() => {
    if (!el || !layer) return;
    const node = el;
    return untrack(() => layer.register(() => ({ id, kind, ink, anchor, order, pinned, anchorEls }), node, view));
  });

  $effect(() => {
    void [anchor, order, pinned];
    untrack(() => layer?.schedule());
  });

  $effect(() => {
    if (!el || !layer) return;
    const node = el;
    const hot = (on: boolean, source: 'note' | 'focus') => layer.setHot(untrack(() => id), on, source);
    const enter = () => hot(true, 'note');
    const leave = () => hot(false, 'note');
    const focusin = () => hot(true, 'focus');
    const focusout = (e: FocusEvent) => {
      if (!(e.relatedTarget instanceof Node && node.contains(e.relatedTarget))) queueMicrotask(() => node.contains(document.activeElement) || hot(false, 'focus'));
    };
    node.addEventListener('mouseenter', enter);
    node.addEventListener('mouseleave', leave);
    node.addEventListener('focusin', focusin);
    node.addEventListener('focusout', focusout);
    return () => {
      node.removeEventListener('mouseenter', enter);
      node.removeEventListener('mouseleave', leave);
      node.removeEventListener('focusin', focusin);
      node.removeEventListener('focusout', focusout);
    };
  });
</script>

<div
  {...rest}
  class="note {cls}"
  class:hot={view.hot}
  class:placed={view.placed}
  class:hidden={view.hidden}
  class:instant={view.instant}
  class:pinned
  data-testid={testid}
  data-note-id={id}
  data-note-kind={kind}
  data-hot={view.hot ? 'true' : 'false'}
  style:top="{view.top}px"
  style:--c="var(--{ink})"
  bind:this={el}
>
  {@render children?.()}
</div>

<style>
  .note {
    position: absolute;
    left: 0;
    right: 0;
    font-size: 14px;
    line-height: 1.48;
    color: var(--ink-2);
    visibility: hidden;
    transition:
      top 0.3s var(--ease),
      left 0.25s var(--ease),
      padding-right 0.25s var(--ease);
  }
  .note.placed:not(.hidden) {
    visibility: inherit;
  }
  .note.placed:not(.pinned) {
    animation: card-in 0.2s var(--ease);
  }
  .note.instant {
    transition:
      left 0.25s var(--ease),
      padding-right 0.25s var(--ease);
  }
  .note.hot {
    left: -3px;
    padding-right: 3px;
  }
  .note :global(p) {
    transition: color 0.2s;
  }
  .note.hot :global(p) {
    color: var(--ink);
  }
  @keyframes card-in {
    from {
      opacity: 0;
      translate: 0 3px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .note,
    .note.instant,
    .note :global(p) {
      transition: none;
    }
    .note.placed:not(.pinned) {
      animation: none;
    }
  }
</style>
