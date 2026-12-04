<script lang="ts">
  import MarginNote from '../MarginNote.svelte';

  let { id, anchor, order, label }: { id: string; anchor: () => Element | null; order: number; label: string } = $props();
</script>

<MarginNote
  {id}
  kind="fake"
  ink="akari"
  anchor={{ type: 'el', el: anchor, align: 'line' }}
  {order}
  anchorEls={() => {
    const a = anchor();
    return a ? [a] : [];
  }}
  testid="fake-note"
>
  <p>{label}</p>
  <button>{label}</button>
</MarginNote>
