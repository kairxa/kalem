<script lang="ts">
  import type { CommentInfo } from '../../../editor/dialect/state';
  import MarginNotes from '../../margin/MarginNotes.svelte';
  import CommentNote from '../CommentNote.svelte';

  let { comment }: { comment: CommentInfo } = $props();
</script>

<MarginNotes column={() => null} meter={() => null}>
  <CommentNote {comment} />
</MarginNotes>
