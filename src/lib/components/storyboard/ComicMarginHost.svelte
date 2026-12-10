<script lang="ts">
  import type { Component } from 'svelte';
  import type { BinderNode } from '../../ipc';
  import { notes } from '../../stores/notes.svelte';
  import { ui } from '../../stores/ui.svelte';

  type PanelProps = { doc: BinderNode };

  let { doc }: { doc: BinderNode | null } = $props();
  let Panel = $state.raw<Component<PanelProps> | null>(null);
  let lastDocId: string | null = null;
  let lastNotesFocus: typeof notes.focus = null;

  $effect(() => {
    const id = doc?.id ?? null;
    if (id !== lastDocId) {
      lastDocId = id;
      ui.comicMarginTab = 'page';
    }
  });

  $effect(() => {
    const cur = notes.focus;
    if (cur !== lastNotesFocus) {
      lastNotesFocus = cur;
      if (doc?.doc_type === 'comic' && cur) {
        ui.revealComicScript(doc.id, 'notes');
      }
    }
  });

  $effect(() => {
    if (doc?.doc_type !== 'comic' || Panel) return;
    let alive = true;
    void import('./ComicMarginPanel.svelte').then(({ default: Comp }) => {
      if (alive) Panel = Comp;
    });
    return () => {
      alive = false;
    };
  });
</script>

{#if doc?.doc_type === 'comic' && ui.comicMarginTab === 'page' && Panel}
  <Panel {doc} />
{/if}

<style>
  :global(.margin[data-comic-page] > .notes) {
    display: none;
  }
</style>
