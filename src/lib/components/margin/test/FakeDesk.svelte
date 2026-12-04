<script lang="ts">
  import MarginNotes from '../MarginNotes.svelte';
  import FakeNote from './FakeNote.svelte';

  let { notes }: { notes: { id: string; line: string; order: number }[] } = $props();
  let column = $state<HTMLElement>();
</script>

<div class="column" data-testid="fake-column" bind:this={column}>
  {#each [...new Set(notes.map((n) => n.line))] as line (line)}
    <span data-testid="line-{line}">{line}</span>
  {/each}
</div>
<MarginNotes column={() => column ?? null} meter={() => null}>
  {#each notes as n (n.id)}
    <FakeNote id={n.id} order={n.order} label={n.id} anchor={() => document.querySelector(`[data-testid="line-${n.line}"]`)} />
  {/each}
</MarginNotes>
