<script lang="ts">
  import { series } from '../../stores/series.svelte';

  let mounted = $state(false);
  $effect(() => {
    if (series.modalOpen) mounted = true;
  });
</script>

{#if mounted}
  {#await import('./SeriesModal.svelte') then m}
    <m.default />
  {:catch}{/await}
{/if}
