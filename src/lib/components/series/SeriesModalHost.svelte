<script lang="ts">
  import type { Component } from 'svelte';
  import { series } from '../../stores/series.svelte';
  import { ui } from '../../stores/ui.svelte';

  let Modal = $state<Component | null>(null);
  let activeLoad: Promise<unknown> | null = null;

  $effect(() => {
    if (!series.modalOpen) {
      activeLoad = null;
      return;
    }
    if (!Modal && !activeLoad) {
      const p = import('./SeriesModal.svelte')
        .then((m) => {
          Modal = m.default;
        })
        .catch((e) => {
          if (activeLoad === p && series.modalOpen && !Modal) {
            series.closeModal();
            ui.report(e);
          }
        })
        .finally(() => {
          if (activeLoad === p) activeLoad = null;
        });
      activeLoad = p;
    }
  });
</script>

{#if Modal}
  <Modal />
{/if}
