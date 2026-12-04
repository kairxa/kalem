<script lang="ts">
  import { onMount } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import type { CommentInfo, FootnoteInfo } from '../../editor/dialect/state';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { notes } from '../../stores/notes.svelte';
  import CommentNote from './CommentNote.svelte';
  import FootnoteNote from './FootnoteNote.svelte';
  import { marginShown } from './run';

  type Item = { kind: 'comment'; at: number; id: string; c: CommentInfo } | { kind: 'footnote'; at: number; id: string; f: FootnoteInfo };

  const items = $derived<Item[]>(
    [
      ...notes.comments.map((c): Item => ({ kind: 'comment', at: c.anchor, id: c.id, c })),
      ...notes.footnotes.map((f): Item => ({ kind: 'footnote', at: f.refs[0].from, id: f.id, f })),
    ].sort((a, b) => a.at - b.at),
  );

  onMount(() => notes.follow(editorView));

  $effect(() => {
    void editorSession.activeId;
    notes.schedule(editorView());
  });
</script>

{#if marginShown()}
  {#each items as item (item.id)}
    {#if item.kind === 'comment'}
      <CommentNote comment={item.c} />
    {:else}
      <FootnoteNote footnote={item.f} />
    {/if}
  {/each}
{/if}
