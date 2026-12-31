<script lang="ts">
  import type { Component } from 'svelte';
  import { mobile } from '../../mobile/hooks.svelte';
  import { cuttings } from '../../stores/cuttings.svelte';
  import { editorialModals } from '../../stores/editorialModals.svelte';
  import { sceneOps } from '../../stores/sceneOps.svelte';
  import { series } from '../../stores/series.svelte';
  import { ui } from '../../stores/ui.svelte';
  import CuttingsHost from './CuttingsHost.svelte';

  let SplitComp = $state<Component | null>(null);
  let MergeComp = $state<Component | null>(null);
  let loadingSplit = false;
  let loadingMerge = false;

  $effect(() => {
    if (sceneOps.splitModal && !SplitComp && !loadingSplit) {
      loadingSplit = true;
      void import('./SplitSceneModal.svelte')
        .then((m) => {
          SplitComp = m.default;
        })
        .catch((e) => {
          sceneOps.splitModal = null;
          ui.report(e);
        })
        .finally(() => {
          loadingSplit = false;
        });
    }
  });

  $effect(() => {
    if (sceneOps.mergeModal && !MergeComp && !loadingMerge) {
      loadingMerge = true;
      void import('./MergeScenesModal.svelte')
        .then((m) => {
          MergeComp = m.default;
        })
        .catch((e) => {
          sceneOps.mergeModal = null;
          ui.report(e);
        })
        .finally(() => {
          loadingMerge = false;
        });
    }
  });
  const desktopOverlayShown = $derived(
    !mobile.isCompact &&
      !cuttings.desktopDocked &&
      cuttings.deskWidth > 0 &&
      cuttings.deskWidth < 808 &&
      ui.view === 'write' &&
      !ui.focus &&
      !ui.comicFullMode &&
      !ui.settingsOpen &&
      !ui.compileOpen &&
      !ui.snapshotOpen &&
      !ui.importOpen &&
      !editorialModals.anyOpen &&
      !series.modalOpen,
  );
</script>

{#if sceneOps.splitModal && SplitComp}
  <SplitComp />
{/if}
{#if sceneOps.mergeModal && MergeComp}
  <MergeComp />
{/if}
<CuttingsHost shown={cuttings.active && (mobile.isCompact || desktopOverlayShown)} overlay />
