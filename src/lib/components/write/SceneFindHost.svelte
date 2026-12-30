<script lang="ts">
  import type { ViewUpdate } from '@codemirror/view';
  import { onMount, untrack, type Component } from 'svelte';
  import { imeRebuild, isComposing } from '../../editor/ime';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { sceneFind } from '../../stores/sceneFind.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';

  let Bar = $state<Component | null>(null);
  let skippedDuringIme = false;

  function hasImeRebuild(u: ViewUpdate): boolean {
    for (const tr of u.transactions) {
      for (const e of tr.effects) if (e.is(imeRebuild)) return true;
    }
    return false;
  }

  function handleViewUpdate(u: ViewUpdate): void {
    if (!sceneFind.open) {
      skippedDuringIme = false;
      return;
    }
    if (isComposing(u.view)) {
      if (u.docChanged) skippedDuringIme = true;
      return;
    }
    if (u.docChanged || skippedDuringIme || hasImeRebuild(u)) {
      skippedDuringIme = false;
      void sceneFind.recompute(false);
    }
  }

  $effect(() => {
    if (!sceneFind.open || Bar) return;
    let alive = true;
    void import('./SceneFindBar.svelte').then((m) => {
      if (alive) Bar = m.default;
    });
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    void editorSession.activeId;
    untrack(() => {
      if (sceneFind.open) void sceneFind.recompute(false, true);
    });
  });

  $effect(() => {
    void settings.formattingMarks;
    untrack(() => {
      if (sceneFind.open) void sceneFind.recompute(false);
    });
  });

  $effect(() => {
    if (ui.view !== 'write' || ui.comicFullMode || !editorSession.activeId) {
      sceneFind.close(false);
    }
  });

  onMount(() => onViewUpdate(handleViewUpdate));
</script>

{#if sceneFind.open && Bar}
  <Bar />
{/if}
